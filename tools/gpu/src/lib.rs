//! wgpu only owns the adapter, resources, dispatch and readback.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    lost: Arc<Mutex<Option<String>>>,
    pub info: Value,
}
pub struct Transfer {
    pub upload: Duration,
    pub compute: Duration,
    pub read: Duration,
}
fn checked<T>(device: &wgpu::Device, f: impl FnOnce() -> Result<T>) -> Result<T> {
    use wgpu::ErrorFilter::*;
    let scopes = [OutOfMemory, Internal, Validation].map(|filter| device.push_error_scope(filter));
    let value = f();
    let mut error = None;
    for scope in scopes.into_iter().rev() {
        if let Some(e) = pollster::block_on(scope.pop()) {
            error = Some(e)
        }
    }
    if let Some(e) = error {
        return Err(e.into());
    }
    value
}

impl Engine {
    pub fn open(api: &str, software: bool, shader: &str, entry: &str) -> Result<Self> {
        let backends = match api {
            "vulkan" => wgpu::Backends::VULKAN,
            "dx12" => wgpu::Backends::DX12,
            "metal" => wgpu::Backends::METAL,
            _ => return Err("expected --gpu-api vulkan|dx12|metal".into()),
        };
        if !wgpu::Instance::enabled_backend_features().contains(backends) {
            return Err("requested API unavailable on this build".into());
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.enumerate_adapters(backends))
            .into_iter()
            .find(|a| {
                use wgpu::DeviceType::*;
                match a.get_info().device_type {
                    Cpu => software,
                    DiscreteGpu | IntegratedGpu => !software,
                    _ => false,
                }
            })
            .ok_or("requested adapter unavailable")?;
        let i = adapter.get_info();
        let info = json!({"adapter":i.name,"kind":format!("{:?}",i.device_type),"vendor":i.vendor,"device":i.device,
          "driver":i.driver,"driver_info":i.driver_info,"api":format!("{:?}",i.backend),
          "shader_sha256":format!("{:x}",Sha256::digest(shader.as_bytes()))});
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let lost = Arc::new(Mutex::new(None));
        let report = lost.clone();
        device.set_device_lost_callback(move |why, msg| {
            *report.lock().unwrap() = Some(format!("{why:?}: {msg}"))
        });
        let pipeline = checked(&device, || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(entry),
                source: wgpu::ShaderSource::Wgsl(shader.into()),
            });
            Ok(
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                }),
            )
        })?;
        Ok(Self {
            device,
            queue,
            pipeline,
            lost,
            info,
        })
    }
    fn wait(&self, commands: Option<wgpu::CommandBuffer>) -> Result<()> {
        let ticket = self.queue.submit(commands);
        self.device.poll(wgpu::PollType::Wait {
            submission_index: ticket,
            timeout: Some(Duration::from_secs(30)),
        })?;
        if let Some(error) = &*self.lost.lock().unwrap() {
            return Err(format!("device lost: {error}").into());
        }
        Ok(())
    }
    /// Storage bindings are consecutive, read-only inputs followed by one output.
    pub fn dispatch(
        &self,
        inputs: &[(&'static str, &[u8])],
        output: &mut [u32],
        groups: [u32; 3],
    ) -> Result<Transfer> {
        let size = std::mem::size_of_val(output) as u64;
        let device = &self.device;
        let limits = device.limits();
        if groups
            .iter()
            .any(|&n| n == 0 || n > limits.max_compute_workgroups_per_dimension)
        {
            return Err(format!("invalid dispatch dimensions {groups:?}").into());
        }
        let limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        for (name, bytes) in inputs
            .iter()
            .map(|(label, data)| (*label, data.len() as u64))
            .chain([("output", size)])
        {
            if bytes == 0 || bytes > limit || bytes % 4 != 0 {
                return Err(format!(
                    "{name} needs {bytes} bytes, expected a nonempty multiple of four up to {limit}"
                )
                .into());
            }
        }
        use wgpu::BufferUsages as U;
        checked(device, || {
            let buffer = |label, size, usage| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let input = |label, contents: &[u8]| {
                let b = buffer(label, contents.len() as u64, U::STORAGE | U::COPY_DST);
                self.queue.write_buffer(&b, 0, contents);
                b
            };
            let result = buffer("output", size, U::STORAGE | U::COPY_SRC);
            let read = buffer("readback", size, U::MAP_READ | U::COPY_DST);
            let now = Instant::now();
            let buffers: Vec<_> = inputs
                .iter()
                .map(|&(label, data)| input(label, data))
                .collect();
            self.wait(None)?;
            let upload = now.elapsed();
            let now = Instant::now();
            let entries: Vec<_> = buffers
                .iter()
                .chain([&result])
                .enumerate()
                .map(|(i, b)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Cerune buffers"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
            }
            self.wait(Some(encoder.finish()))?;
            let compute = now.elapsed();
            let now = Instant::now();
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&result, 0, &read, 0, size);
            self.wait(Some(encoder.finish()))?;
            let (tx, rx) = std::sync::mpsc::channel();
            read.map_async(wgpu::MapMode::Read, .., move |r| {
                let _ = tx.send(r);
            });
            device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })?;
            rx.recv_timeout(Duration::from_secs(1))??;
            output.copy_from_slice(bytemuck::cast_slice(&read.slice(..).get_mapped_range()?));
            read.unmap();
            Ok(Transfer {
                upload,
                compute,
                read: now.elapsed(),
            })
        })
    }
}

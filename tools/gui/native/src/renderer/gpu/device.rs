//! wgpu only owns the adapter, resources, dispatch and readback.
use crate::Result;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    lost: Arc<Mutex<Option<String>>>,
    pub info: Value,
}
pub(super) struct Transfer {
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
    pub fn open(api: &str, software: bool) -> Result<Self> {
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
          "shader_sha256":format!("{:x}",Sha256::digest(include_bytes!("raster.wgsl")))});
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let lost = Arc::new(Mutex::new(None));
        let report = lost.clone();
        device.set_device_lost_callback(move |why, msg| {
            *report.lock().unwrap() = Some(format!("{why:?}: {msg}"))
        });
        let pipeline = checked(&device, || {
            let module = device.create_shader_module(wgpu::include_wgsl!("raster.wgsl"));
            Ok(
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("Cerune raster"),
                    layout: None,
                    module: &module,
                    entry_point: Some("paint"),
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
    pub fn paint(
        &self,
        scene: &[u32],
        bins: &[u32],
        masks: &[u8],
        pixels: &mut [u32],
    ) -> Result<Transfer> {
        let (w, h) = (scene[0], scene[1]);
        let size = u64::from(w) * u64::from(h) * 4;
        let device = &self.device;
        if size > device.limits().max_storage_buffer_binding_size {
            return Err(format!(
                "color buffer needs {size} bytes, device permits {}",
                device.limits().max_storage_buffer_binding_size
            )
            .into());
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
            let color = buffer("color", size, U::STORAGE | U::COPY_SRC);
            let read = buffer("readback", size, U::MAP_READ | U::COPY_DST);
            let now = Instant::now();
            let shapes = input("shapes", bytemuck::cast_slice(scene));
            let index = input("tile index", bytemuck::cast_slice(bins));
            let glyphs = input("glyphs", masks);
            self.wait(None)?;
            let upload = now.elapsed();
            let now = Instant::now();
            let entries = [&shapes, &index, &glyphs, &color];
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Cerune raster"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &std::array::from_fn::<_, 4, _>(|i| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: entries[i].as_entire_binding(),
                }),
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            self.wait(Some(encoder.finish()))?;
            let compute = now.elapsed();
            let now = Instant::now();
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&color, 0, &read, 0, size);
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
            pixels.copy_from_slice(bytemuck::cast_slice(&read.slice(..).get_mapped_range()?));
            read.unmap();
            Ok(Transfer {
                upload,
                compute,
                read: now.elapsed(),
            })
        })
    }
}

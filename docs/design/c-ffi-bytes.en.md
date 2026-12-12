# Passing bytes to C

[日本語](c-ffi-bytes.ja.md) · [C registration](c-ffi.en.md) · [C prototypes](../../src/runtime/ffi/abi/cerune_ffi_bytes_v1.h)

The [example](../../examples/ffi/bytes.ceru) selects `00 FF 0D 0A` from the middle of an array and requests at most four output bytes.

```ceru
result: = ffi::call_bytes(name, borrow data, 4u64);
```

## Who owns the output

| Registered ABI | During the call | After return |
| --- | --- | --- |
| `cerune-buffer-v1` | C writes into a buffer provided by Cerune | Cerune transfers the reported prefix to an array and drops the temporary buffer |
| `cerune-owned-v1` | C allocates storage and returns a pointer | Cerune copies the reported prefix and passes the original pointer to the registered release function once |

In both cases C may read the input during the call only. C must respect the output capacity and the lifetime of borrowed pointers. The operator must verify the library and prototypes. C has direct access to process memory.

Cerune reserves the full output array before the call. A capacity of four bytes costs 32 bytes of array storage. Contiguous transfer buffers also hold the selected input and the bounded output. The C library manages its own allocation costs.

Every non-null pointer returned by C requires one release, even after failure, a zero-length result or invalid counts. The release function takes ownership even when reporting an error. Retrying could double free the pointer. Cerune records the return code and finishes the operation. A missing release symbol returns `MissingSymbol` before calling the allocator.

## Reading results and traces

In `ByteOutcome`, `called` and `release_called` indicate that each function returned. The respective return codes are `code` and `release_code`, with zero for an absent call. The `owner` field records the registered mode. Check `release_called` for an actual transfer of C storage.

| status | Meaning |
| --- | --- |
| `Ok` | C reported success and processed `processed` input bytes |
| `CallFailed` | C returned a nonzero code. Valid partial output remains in `bytes` |
| `InvalidResult` | The input count exceeded the input length, the output count exceeded capacity or a positive length came with a null pointer. The resulting array is empty |
| `ReleaseFailed` | Release reported an error after successful processing. If both failed, the processing error takes priority and both codes remain available |

Registration and permission errors match [scalar calls](c-ffi.en.md). The `ffi-bytes` rows of `--trace` record the call site, binding index, owner, input length, capacity, reported `processed` and `written`, actual `copied` bytes and both codes. Absent codes are JSON `null`. Payloads, context and pointers stay out of the trace. Verifying internal handles and actual deallocation requires instrumentation in the C library.

## Registration example

Supply an absolute path to the trusted library. The operator can supply an optional UTF-8 `context` string, passed to C with a terminating NUL. It defaults to the empty string.

```json
{
  "schema": "cerune-ffi-v1",
  "functions": [
    {"name":"full","library":"/opt/example/libprobe.so","symbol":"copy_buffer","abi":"cerune-buffer-v1"},
    {"name":"partial","library":"/opt/example/libprobe.so","symbol":"copy_owned","abi":"cerune-owned-v1","release":"release_output","context":"partial"}
  ]
}
```

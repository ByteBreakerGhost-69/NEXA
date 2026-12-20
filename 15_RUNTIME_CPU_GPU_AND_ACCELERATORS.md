# PRD 15 — Runtime, CPU Parallelism, GPU & Accelerators

## 1. Delivery order
CPU is the reference execution target. Implement sequential CPU first, then safe CPU task/parallel execution, then one GPU backend selected by M0 research. Other devices remain capability-gated future targets.

## 2. Parallel model decision
Evaluate two distinct models before choosing: (A) task/dataflow parallelism for host CPU work; (B) bulk synchronous SPMD kernel model for GPU work. Do not pretend a single abstract “parallel” construct has identical cost or synchronization semantics on all devices.

## 3. GPU model
The GPU API must specify grid, block/workgroup, thread/lane identity, synchronization scopes, memory spaces, transfers, atomics, barriers, kernel launch, and error handling. CUDA documentation illustrates thread/block/grid hierarchy and non-uniform synchronization scopes. References: https://docs.nvidia.com/cuda/cuda-programming-guide/02-basics/writing-cuda-kernels.html and https://docs.nvidia.com/cuda/cuda-programming-guide/05-appendices/cuda-cpp-memory-model.html.

## 4. Device memory
Distinguish host memory, device global memory, shared/local memory, managed/unified memory, pinned/staging buffers, and device-local resources. Ownership and lifetime are explicit. Transfer and synchronization costs are observable in profiler output.

## 5. Backend architecture
Use adapter-based backend support. MLIR GPU dialect is a candidate abstraction, but its documentation warns that it may change; isolate version-sensitive interfaces and pin versions. Reference: https://mlir.llvm.org/docs/Dialects/GPU/.

## 6. Offload policy
Automatic placement requires cost estimate plus profile/shape information. Compiler should explain estimated transfer/launch costs. CPU fallback is allowed only where semantics are equivalent. Out-of-memory/device-lost/kernel-fault are typed runtime errors.

## 7. AI accelerators
Treat TPU/NPU/vendor AI accelerators as separate adapters. Distinguish tensor arithmetic, inference, training, and specialized kernels. Do not claim generic accelerator portability before at least one adapter exists and is tested.

## 8. Acceptance criteria
CPU backend passes full applicable suite. One GPU backend has declared supported feature subset. Unsupported features fail clearly. Kernel bounds/synchronization and host-device lifecycle tests pass. Benchmarks report transfer and kernel time separately.

//! The steady-state processing path must not allocate. This file holds a single
//! test because the heap profiler is process wide.

use limare::{Budget, Effect, Processor, Profile, SmartMixer, TransitionMixer};

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

#[test]
fn steady_state_processing_does_not_allocate() {
    let _profiler = dhat::Profiler::builder().testing().build();
    // Noise, the same on both channels.
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let block: Vec<f32> = (0..960)
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            [0.8 * ((state >> 40) as f32 / (1_u64 << 24) as f32 - 0.5); 2]
        })
        .collect();
    let mut out = Vec::with_capacity(Processor::output_capacity(960));
    let mut failures = Vec::new();
    for effect in Effect::ALL {
        if let Some(mut mixer) = TransitionMixer::new(effect) {
            let before = dhat::HeapStats::get().total_blocks;
            for _ in 0..100 {
                out.clear();
                mixer.mix(&block, &block, &mut out);
            }
            let allocations = dhat::HeapStats::get().total_blocks - before;
            if allocations != 0 {
                failures.push((effect.key(), allocations));
            }
            continue;
        }
        let mut profile = Profile::new();
        profile.on(effect).unwrap();
        let mut p = Processor::new(&profile, &Budget::new(u32::MAX)).unwrap();
        for _ in 0..100 {
            out.clear();
            p.process(&block, &mut out);
        }
        let before = dhat::HeapStats::get().total_blocks;
        // Ten seconds covers every internal cycle.
        for _ in 0..500 {
            out.clear();
            p.process(&block, &mut out);
        }
        let allocations = dhat::HeapStats::get().total_blocks - before;
        if allocations != 0 {
            failures.push((effect.key(), allocations));
        }
    }
    let mut mixer = SmartMixer::new(48_000, 1.2);
    let before = dhat::HeapStats::get().total_blocks;
    for _ in 0..100 {
        out.clear();
        mixer.mix(&block, &block, &mut out);
    }
    let allocations = dhat::HeapStats::get().total_blocks - before;
    assert_eq!(allocations, 0, "smart mixer");
    assert!(failures.is_empty(), "allocations: {failures:?}");
}

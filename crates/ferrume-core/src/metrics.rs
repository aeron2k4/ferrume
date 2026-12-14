use cpu_time::ThreadTime;
use std::io;
use std::time::Instant;

/// One VM's heap occupancy in object slots and lifetime counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuntimeStats {
    pub heap_live: usize,
    pub heap_capacity: usize,
    pub gc_count: usize,
    pub swept_total: usize,
    pub frames: u64,
}

/// A snapshot suitable for sending to the manager.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub stats: RuntimeStats,
    /// Percentage of one logical CPU used by the VM worker during this interval.
    pub cpu_percent: f64,
    /// Successful Canvas paints per second during this interval.
    pub fps: f64,
}

/// Create and sample on one dedicated VM worker. ThreadTime prevents moving
/// the baseline to another thread. Start a new sampler when replacing the VM.
#[derive(Debug)]
pub struct MetricsSampler {
    wall: Instant,
    cpu: ThreadTime,
    frames: u64,
}

impl MetricsSampler {
    pub fn new(stats: RuntimeStats) -> io::Result<Self> {
        Ok(Self {
            cpu: ThreadTime::try_now()?,
            wall: Instant::now(),
            frames: stats.frames,
        })
    }

    /// A failed clock read leaves the previous baseline intact.
    pub fn sample(&mut self, stats: RuntimeStats) -> io::Result<Metrics> {
        let next = Self::new(stats)?;
        let elapsed = next.wall.duration_since(self.wall);
        if elapsed.is_zero() {
            return Ok(Metrics {
                stats,
                ..Metrics::default()
            });
        }
        let cpu = next
            .cpu
            .as_duration()
            .saturating_sub(self.cpu.as_duration());
        let frames = next.frames.wrapping_sub(self.frames);
        *self = next;
        Ok(Metrics {
            stats,
            cpu_percent: cpu.div_duration_f64(elapsed).min(1.0) * 100.0,
            fps: frames as f64 / elapsed.as_secs_f64(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn rates_use_interval_deltas_and_worker_cpu() {
        let mut stats = RuntimeStats {
            frames: 100,
            ..RuntimeStats::default()
        };
        let mut sampler = MetricsSampler::new(stats).unwrap();
        let start = sampler.wall;
        while sampler.cpu.try_elapsed().unwrap() < Duration::from_millis(20) {
            std::hint::spin_loop();
        }
        stats.frames += 3;
        stats.gc_count = 2;
        let busy = sampler.sample(stats).unwrap();
        assert_eq!(busy.stats, stats);
        assert!(busy.cpu_percent > 0.0 && busy.cpu_percent <= 100.0);
        assert_eq!(busy.fps, 3.0 / (sampler.wall - start).as_secs_f64());

        std::thread::sleep(Duration::from_millis(30));
        let idle = sampler.sample(stats).unwrap();
        assert_eq!(idle.fps, 0.0);
        assert!(idle.cpu_percent < 50.0);
    }
}

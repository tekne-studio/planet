//! What a frame costs, for a shell that asks: the GPU's time of each pass
//! where the device writes timestamps, the CPU's of each step of placing
//! the foliage by a clock the shell lends, and what was drawn of it. A GPU
//! may run the next pass while the last one finishes, so a pass's time is no
//! share of the frame's: a draw is priced by what the frame saves without it
//! ([`Without`]). In the world none of it is on, and a frame draws as it
//! always does.

use std::sync::{Arc, Mutex};

use crate::foliage::{Counted, FORMS, Spent};
use crate::shadow::CASCADES;

/// What the last frames measured of the first view.
#[derive(Clone, Debug, Default)]
pub struct Measured {
    /// Whether the device writes timestamps: without, `passes` stays empty.
    pub timed: bool,
    /// The frames drawn since the measure began: `spent` is the last one's.
    pub drawn: u64,
    /// The frame, by `drawn`'s count, that `passes` were read back from: a
    /// shell that reads while frames go on tells a new reading by it.
    pub read: u64,
    /// What that frame left out.
    pub without: Without,
    /// The GPU's milliseconds of each pass of the frame read back, in the
    /// order drawn, the passes of one name summed: a cascade faded between
    /// two steps of the sun is drawn twice. `"frame"` first, from the start
    /// of its first pass to the end of its last.
    pub passes: Vec<(&'static str, f64)>,
    /// What the CPU spent placing the foliage, the last frame.
    pub spent: Spent,
    /// What the foliage drew, in view then in each cascade.
    pub counted: [Counted; 1 + CASCADES],
}

impl Measured {
    /// All of it as JSON, for a shell to write down or hand to a page.
    pub fn json(&self) -> String {
        let list = |items: Vec<String>| items.join(", ");
        let passes = list(
            self.passes
                .iter()
                .map(|(label, ms)| format!("\"{label}\": {ms:.4}"))
                .collect(),
        );
        let counted = list(
            self.counted
                .iter()
                .map(|counted| {
                    format!(
                        "{{\"forms\": {:?}, \"draws\": {}, \"triangles\": {:?}}}",
                        counted.forms, counted.draws, counted.triangles
                    )
                })
                .collect(),
        );
        let Spent {
            gather_ms,
            write_ms,
        } = self.spent;
        format!(
            "{{\"timed\": {}, \"drawn\": {}, \"read\": {}, \"without\": {{\"view\": {}, \"cascades\": {:?}, \"forms\": {:?}}}, \
             \"passes_ms\": {{{passes}}}, \"spent_ms\": {{\"gather\": {gather_ms:.4}, \"write\": {write_ms:.4}}}, \
             \"counted\": [{counted}]}}",
            self.timed,
            self.drawn,
            self.read,
            self.without.view,
            self.without.cascades,
            self.without.forms,
        )
    }
}

/// Which of the foliage's draws a measure leaves out of the frame, each
/// priced by the time the frame saves without it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Without {
    pub view: bool,
    pub cascades: [bool; CASCADES],
    /// The forms of the view's foliage left out, near to far.
    pub forms: [bool; FORMS],
}

/// The passes of a frame, as a measure names them.
pub(crate) const FRAME: &str = "frame";
pub(crate) const OUTPUT: &str = "output";
pub(crate) const VIEW: &str = "view";
pub(crate) const CROWNS: &str = "crowns";
pub(crate) const CASCADE: [&str; CASCADES] = ["cascade 0", "cascade 1", "cascade 2"];

/// A measure running on a renderer.
pub(crate) struct Measure {
    pub timer: Option<Timer>,
    pub clock: Option<fn() -> f64>,
    pub without: Without,
    pub measured: Arc<Mutex<Measured>>,
}

impl Measure {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, clock: Option<fn() -> f64>) -> Measure {
        let timer = Timer::new(device, queue);
        Measure {
            measured: Arc::new(Mutex::new(Measured {
                timed: timer.is_some(),
                ..Measured::default()
            })),
            timer,
            clock,
            without: Without::default(),
        }
    }

    /// The timestamps a pass named `label` writes this frame, if any.
    pub fn writes(&mut self, label: &'static str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.timer.as_mut()?.writes(label)
    }
}

/// The most passes a frame times.
const PASSES: u32 = 16;

/// Timestamps at the start and end of each pass, resolved and read back a
/// frame at a time: a frame times nothing while the last one is still
/// being read.
pub(crate) struct Timer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    /// Nanoseconds a tick.
    period_ns: f64,
    /// The passes this frame times, each a pair of queries in this order.
    labels: Vec<&'static str>,
    /// This frame, by the measure's count, and what it leaves out.
    frame: (u64, Without),
    /// Whether this frame times its passes.
    timing: bool,
    /// Whether the readback is in flight.
    busy: Arc<Mutex<bool>>,
}

impl Timer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Timer> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let size = u64::from(PASSES) * 2 * size_of::<u64>() as u64;
        Some(Timer {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("measure"),
                ty: wgpu::QueryType::Timestamp,
                count: PASSES * 2,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("measure resolve"),
                size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            readback: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("measure readback"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            period_ns: f64::from(queue.get_timestamp_period()),
            labels: Vec::new(),
            frame: (0, Without::default()),
            timing: false,
            busy: Arc::new(Mutex::new(false)),
        })
    }

    /// Starts a frame: the `drawn`th, leaving out what `without` says.
    pub fn begin(&mut self, drawn: u64, without: Without) {
        self.labels.clear();
        self.frame = (drawn, without);
        self.timing = !*self.busy.lock().expect("unpoisoned");
    }

    fn writes(&mut self, label: &'static str) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        if !self.timing || self.labels.len() as u32 == PASSES {
            return None;
        }
        let at = self.labels.len() as u32 * 2;
        self.labels.push(label);
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(at),
            end_of_pass_write_index: Some(at + 1),
        })
    }

    /// Ends a frame: every timestamp resolved and copied to be read.
    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if !self.timing || self.labels.is_empty() {
            self.timing = false;
            return;
        }
        let queries = self.labels.len() as u32 * 2;
        encoder.resolve_query_set(&self.set, 0..queries, &self.resolve, 0);
        let bytes = u64::from(queries) * size_of::<u64>() as u64;
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, bytes);
    }

    /// Reads the frame just submitted back into `measured`, when the GPU is
    /// done with it.
    pub fn read(&mut self, measured: &Arc<Mutex<Measured>>) {
        if !self.timing {
            return;
        }
        *self.busy.lock().expect("unpoisoned") = true;
        let (busy, measured) = (self.busy.clone(), measured.clone());
        let (readback, labels, period_ns, (frame, without)) = (
            self.readback.clone(),
            self.labels.clone(),
            self.period_ns,
            self.frame,
        );
        let bytes = labels.len() as u64 * 2 * size_of::<u64>() as u64;
        self.readback
            .slice(..bytes)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_ok() {
                    let mapped = readback.slice(..bytes).get_mapped_range().expect("mapped");
                    let ticks: &[u64] = bytemuck::cast_slice(&mapped);
                    let ms = |ticks: u64| ticks as f64 * period_ns / 1e6;
                    let first = ticks.iter().step_by(2).min().copied().unwrap_or(0);
                    let last = ticks.iter().skip(1).step_by(2).max().copied().unwrap_or(0);
                    let mut passes = vec![(FRAME, ms(last.saturating_sub(first)))];
                    for (label, pair) in labels.iter().zip(ticks.chunks_exact(2)) {
                        let spent = ms(pair[1].saturating_sub(pair[0]));
                        match passes.iter_mut().find(|(named, _)| named == label) {
                            Some((_, sum)) => *sum += spent,
                            None => passes.push((label, spent)),
                        }
                    }
                    drop(mapped);
                    readback.unmap();
                    let mut measured = measured.lock().expect("unpoisoned");
                    measured.passes = passes;
                    measured.read = frame;
                    measured.without = without;
                }
                *busy.lock().expect("unpoisoned") = false;
            });
    }
}

//! The live view's samples, drawn on a thread of their own so that the
//! interface stays smooth beside them.
//!
//! The graphics card does one job after the other: a sample of the whole
//! view, sent as one, held up the interface's own frame behind it for as
//! long as it took (a tenth of a second near trees, on an Apple M4).
//! Here a sample is drawn a band of rows at a time, each some [`BAND_MS`]
//! long by what the rows took before, [`AHEAD`] of them sent at most: the
//! interface's frame waits for those alone. (One at a time, the card stood
//! idle between two, and a sample took a tenth longer.) A thread sends
//! them, not the interface's frames, or the card would stand idle from the
//! end of a band to the next frame.
//!
//! The image shown is only written once a sample is whole, by one last pass
//! over it (or the denoiser's): it never shows a sample half added. The
//! samples themselves are the ones [`Renderer::render`] adds, bit for bit.

use crate::gpu::{DENOISE_STRIDE, Params, RESOLVE, denoise_dispatch, denoise_schedule, denoise_words, seed};
use crate::look::Drawing;
use crate::rain::Rain;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(doc)]
use crate::gpu::Renderer;

/// How long a band should keep the graphics card, in milliseconds, and how
/// many are sent before the first is done: together, half a frame at 60 a
/// second.
const BAND_MS: f32 = 4.0;
const AHEAD: usize = 2;
/// The bands a sample is of at most: the more, the more is lost between
/// them. When another app keeps the graphics card, each takes longer
/// whatever its size, and making them ever smaller would not help.
const MOST_BANDS: u32 = 64;
/// The costs of a look's lines, among the rows' (after whole samples' and
/// coarse ones').
const INK: usize = 2;
/// Workgroups are 8 pixels high: a band is of whole ones, or two would write
/// the same rows.
const GROUP: u32 = 8;
/// The view asks for samples each frame it is shown; past this long without,
/// it no longer is, and the thread stops.
const LEASE: Duration = Duration::from_millis(500);

/// Until when samples asked for now are drawn.
pub(crate) fn lease() -> Instant {
    Instant::now() + LEASE
}

/// What a view asks the samples to be drawn as, which may change from one to
/// the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Wants {
    /// Samples up to which to add.
    pub until: u32,
    /// Those the view stops at: its last image is always drawn.
    pub last: u32,
    pub denoise: bool,
    /// The image shown is kept.
    pub hold: bool,
}

/// The samples being added to an image, and all a thread needs to.
pub(crate) struct Run {
    pub params: Params,
    /// While the view moves: what to draw once this is, the view having
    /// moved on.
    pub next: Option<Params>,
    pub trace: wgpu::BindGroup,
    pub filter: [wgpu::BindGroup; 2],
    pub coarse: bool,
    pub cap: u32,
    /// (All as of the last job sent, done or not.)
    /// Whole samples added up, the count the seed is made from, and the
    /// times the image was drawn since the view last looked.
    pub samples: u32,
    pub frame: u32,
    pub drawn: u64,
    pub wants: Wants,
    /// Draw the image anew from the samples, whatever the denoiser's pace.
    pub redraw: bool,
    pub lease: Instant,
    pub at: At,
    /// Drawn in a look of its own, not traced.
    pub look: Option<LookRun>,
    /// What draws the rain's drops over the image, if it rains.
    pub rain: Option<Rain>,
    /// What traces the samples of a scene with smoke.
    pub tracer: Option<wgpu::ComputePipeline>,
}

/// The look an image is drawn in, and the scene's state its map of the
/// ground is made from.
#[derive(Clone)]
pub(crate) struct LookRun {
    pub drawing: Drawing,
    pub scene: u64,
}

/// What of a sample is next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum At {
    /// The rows from this one on (0: a sample not begun).
    Row(u32),
    /// The image, from this pass of the denoiser on: of the sample just
    /// drawn, or of those there were (`false`).
    Filter(u32, bool),
    /// A look's: a job of the map of the ground, before a sample; the lines,
    /// from this row on, once all rows are seen; the image shown (`true`: with
    /// the sample just drawn).
    Ground(u32),
    Ink(u32),
    Show(bool),
}

impl Run {
    pub fn whole(&self) -> bool {
        self.at == At::Row(0)
    }

    /// The rows a workgroup covers.
    fn unit(&self) -> u32 {
        GROUP << self.params.info[3]
    }

    /// Samples the image is the mean of, once the one being drawn is in.
    fn counted(&self, samples: u32) -> u32 {
        if self.cap > 0 { samples.min(self.cap) } else { samples }.max(1)
    }

    /// Whether there is something to draw.
    pub fn working(&self) -> bool {
        !self.whole() || self.next.is_some() || self.samples < self.wants.until || (self.redraw && self.samples > 0 && !self.wants.hold)
    }

    /// How the image is drawn from `samples` whole ones: not at all, as they
    /// are, or through the denoiser.
    fn finish(&self, samples: u32) -> Finish {
        let w = self.wants;
        if w.hold {
            return Finish::Keep;
        }
        let n = self.counted(samples);
        if !w.denoise || (!self.coarse && denoise_schedule(n).1 <= 0.0) {
            return Finish::Plain;
        }
        // After every one of the first 16, then every 8th (see
        // `Renderer::denoise_due`), and the last.
        if self.coarse || n <= 16 || n.is_multiple_of(8) || samples >= w.last || self.redraw { Finish::Denoise } else { Finish::Keep }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finish {
    Keep,
    Plain,
    Denoise,
}

/// What rows took the graphics card, by the workgroups' rows they are of.
#[derive(Debug, Default)]
struct Costs {
    /// Milliseconds each; 0: not known.
    rows: Vec<f32>,
    /// The last measured of this sample.
    recent: f32,
    /// How many the last band had.
    band: u32,
}

impl Costs {
    /// The rows a band from `from` on has, `all` in the image. `trusted`:
    /// what is known of them was measured of this very image; if not, no row
    /// is taken for quicker than the last ones were, or than the middling.
    fn plan(&mut self, from: u32, all: u32, trusted: bool) -> u32 {
        if self.rows.len() != all as usize {
            *self = Costs { rows: vec![0.0; all as usize], ..Default::default() };
        }
        let known = self.rows.iter().filter(|c| **c > 0.0);
        let mean = known.clone().sum::<f32>() / known.count().max(1) as f32;
        let floor = if from == 0 { mean } else { self.recent };
        let least = all.div_ceil(MOST_BANDS).min(all - from);
        if floor == 0.0 {
            // Nothing known at all: a little, to see.
            return least;
        }
        let (mut n, mut sum) = (0, 0.0);
        while from + n < all {
            let c = self.rows[(from + n) as usize];
            sum += if c == 0.0 || !trusted { c.max(floor) } else { c };
            if n > 0 && sum > BAND_MS {
                break;
            }
            n += 1;
        }
        // (And growing by degrees: what comes may take longer.)
        if trusted { n } else { n.min(self.band.max(1) * 3) }.max(least)
    }

    fn measured(&mut self, from: u32, n: u32, ms: f32) {
        let each = (ms / n.max(1) as f32).max(1e-4);
        self.recent = each;
        self.band = n;
        for c in self.rows.iter_mut().skip(from as usize).take(n as usize) {
            *c = settle(*c, each);
        }
    }
}

/// What is known of a cost, `before` (0: nothing), once it took `now`.
/// Slower than before, maybe the interface's frame was drawn meanwhile: only
/// partly believed.
fn settle(before: f32, now: f32) -> f32 {
    if before > 0.0 && now > before { before * 0.7 + now * 0.3 } else { now }
}

#[derive(Default)]
struct State {
    run: Option<Run>,
    quit: bool,
    /// The longest job sent since last asked, in milliseconds.
    longest: f32,
}

pub(crate) struct Shared {
    device: wgpu::Device,
    queue: wgpu::Queue,
    trace: wgpu::ComputePipeline,
    filter: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    filter_params: wgpu::Buffer,
    state: Mutex<State>,
    signal: Condvar,
}

/// The thread, made with the first samples asked of it, and what it shares
/// with the renderer.
pub(crate) struct Live {
    shared: Arc<Shared>,
    started: bool,
}

impl Live {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, trace: &wgpu::ComputePipeline, filter: &wgpu::ComputePipeline, params: &wgpu::Buffer, filter_params: &wgpu::Buffer) -> Self {
        let shared = Shared {
            device: device.clone(),
            queue: queue.clone(),
            trace: trace.clone(),
            filter: filter.clone(),
            params: params.clone(),
            filter_params: filter_params.clone(),
            state: Mutex::default(),
            signal: Condvar::new(),
        };
        Self { shared: Arc::new(shared), started: false }
    }

    /// What is being drawn, if anything: `f` looks at it, or changes it,
    /// between two bands.
    pub fn with<R>(&self, f: impl FnOnce(&mut Run) -> R) -> Option<R> {
        let mut state = self.shared.lock();
        let out = state.run.as_mut().map(f);
        drop(state);
        self.shared.signal.notify_one();
        out
    }

    /// Draw `run` in place of what was.
    pub fn start(&mut self, run: Run) {
        self.shared.lock().run = Some(run);
        if !std::mem::replace(&mut self.started, true) {
            let shared = self.shared.clone();
            let spawned = std::thread::Builder::new().name("massif render samples".into()).spawn(move || shared.work());
            if let Err(e) = spawned {
                log::warn!("the render's thread: {e}");
                self.started = false;
            }
        }
        self.shared.signal.notify_one();
    }

    /// Draw no more: what was being drawn, as far as it came. Nothing of it
    /// is sent to the graphics card once this returns.
    pub fn stop(&self) -> Option<Run> {
        self.shared.lock().run.take()
    }

    /// The longest job of the graphics card since last asked (ms).
    pub fn longest(&self) -> f32 {
        std::mem::take(&mut self.shared.lock().longest)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.run = None;
        state.quit = true;
        drop(state);
        self.shared.signal.notify_one();
    }
}

/// A job sent to the graphics card.
struct Sent {
    /// What it has: the workgroups' rows from the first, and which of the
    /// costs are theirs, or passes of the denoiser (0: something else).
    rows: Option<(u32, usize)>,
    n: u32,
    since: Instant,
    done: Arc<AtomicBool>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn work(&self) {
        // The rows' costs, of whole samples, of coarse ones and of a look's
        // lines; those of a pass of the denoiser.
        let mut costs = [Costs::default(), Costs::default(), Costs::default()];
        let mut pass_ms = 0.0f32;
        let mut sent: VecDeque<Sent> = VecDeque::new();
        let mut last = Instant::now();

        loop {
            let mut state = self.lock();
            loop {
                if state.quit {
                    return;
                }
                match &mut state.run {
                    Some(run) if sent.len() < AHEAD && run.working() && Instant::now() < run.lease => sent.push_back(self.send(run, &mut costs, pass_ms)),
                    _ if !sent.is_empty() => break,
                    _ => state = self.signal.wait(state).unwrap_or_else(|e| e.into_inner()),
                }
            }
            drop(state);
            let job = sent.pop_front().expect("one was sent");
            if !self.wait(&job, last) {
                // The graphics card is lost: the interface finds out by
                // itself.
                self.lock().run = None;
                sent.clear();
                continue;
            }
            // From when the one before it was done, if it waited for it.
            let ms = job.since.max(last).elapsed().as_secs_f32() * 1000.0;
            last = Instant::now();
            {
                let mut state = self.lock();
                state.longest = state.longest.max(ms);
            }
            match job.rows {
                Some((from, of)) => costs[of].measured(from, job.n, ms),
                None if job.n == 0 => {}
                None => pass_ms = settle(pass_ms, ms / job.n.max(1) as f32),
            }
        }
    }

    /// Send the next job of `run`.
    fn send(&self, run: &mut Run, costs: &mut [Costs; 3], pass_ms: f32) -> Sent {
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("massif render band") });
        let [w, h, ..] = run.params.size;
        let (n, next, adds, draws);
        let at = match run.at {
            // Nothing to add: the image alone.
            At::Row(0) if run.samples >= run.wants.until && run.look.is_some() => At::Show(false),
            At::Row(0) if run.samples >= run.wants.until => At::Filter(0, false),
            at => at,
        };
        match at {
            At::Row(y) => {
                let unit = run.unit();
                let all = h.div_ceil(unit);
                let known = &mut costs[run.coarse as usize];
                let band = known.plan(y / unit, all, run.samples > 0);
                run.params.lens[3] = y as f32;
                run.params.history[2] = y >> run.params.info[3];
                run.params.size[2] = seed(run.frame);
                run.params.size[3] = run.samples;
                // (The image is drawn from the samples, once whole.)
                run.params.flags[0] = 1;
                self.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&run.params));
                if let Some(look) = &run.look {
                    look.drawing.encode_look(&mut encoder, &run.trace, band * unit);
                } else {
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("massif render trace"), timestamp_writes: None });
                    pass.set_pipeline(run.tracer.as_ref().or(run.rain.as_ref().map(Rain::trace)).unwrap_or(&self.trace));
                    pass.set_bind_group(0, &run.trace, &[]);
                    pass.dispatch_workgroups(w.div_ceil(unit), band, 1);
                }
                let end = y + band * unit;
                n = band;
                if end < h {
                    (next, adds, draws) = (At::Row(end), false, false);
                } else if run.look.is_some() {
                    (next, adds, draws) = (At::Ink(0), false, false);
                } else {
                    let finish = run.finish(run.samples + 1);
                    if finish == Finish::Plain {
                        self.resolve(&mut encoder, run, run.samples + 1);
                    }
                    let filtered = finish == Finish::Denoise;
                    next = if filtered { At::Filter(0, true) } else { At::Row(0) };
                    (adds, draws) = (!filtered, finish == Finish::Plain);
                }
            }
            At::Filter(from, of_new) => {
                let samples = run.samples + of_new as u32;
                let counted = run.counted(samples);
                let words = denoise_words(counted, run.coarse, 1.0);
                let all = words.len() as u32 / DENOISE_STRIDE as u32;
                // (The view may have taken another image meanwhile, to keep,
                // or the denoiser been turned off.)
                let finish = if run.wants.hold || run.wants.denoise { Finish::Denoise } else { Finish::Plain };
                if run.wants.hold || finish == Finish::Plain || (from == 0 && run.finish(samples) == Finish::Plain) {
                    if !run.wants.hold {
                        self.resolve(&mut encoder, run, samples);
                    }
                    (n, next, adds, draws) = (1, At::Row(0), of_new, !run.wants.hold);
                } else {
                    if from == 0 {
                        self.queue.write_buffer(&self.filter_params, 0, &words);
                    }
                    let fit = if pass_ms > 0.0 { (BAND_MS / pass_ms) as u32 } else { 1 };
                    n = fit.clamp(1, all - from);
                    denoise_dispatch(&mut encoder, &self.filter, &run.filter, [w, h], all, from..from + n);
                    let end = from + n == all;
                    if end {
                        self.rain(&mut encoder, run, samples);
                    }
                    next = if end { At::Row(0) } else { At::Filter(from + n, of_new) };
                    (adds, draws) = (end && of_new, end);
                }
            }
            At::Ground(k) => {
                let look = run.look.as_ref().expect("a look's");
                run.params.lens[3] = look.drawing.ground_job(k).unwrap_or(0) as f32;
                self.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&run.params));
                let last = look.drawing.encode_ground(&mut encoder, &run.trace, k, look.scene);
                (n, next, adds, draws) = (0, if last { At::Row(0) } else { At::Ground(k + 1) }, false, false);
            }
            At::Ink(y) => {
                let look = run.look.as_ref().expect("a look's");
                let band = costs[INK].plan(y / GROUP, h.div_ceil(GROUP), true);
                run.params.lens[3] = y as f32;
                self.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&run.params));
                look.drawing.encode_ink(&mut encoder, &run.trace, band * GROUP);
                let end = y + band * GROUP;
                (n, next, adds, draws) = (band, if end < h { At::Ink(end) } else { At::Show(true) }, false, false);
            }
            At::Show(of_new) => {
                run.look.as_ref().expect("a look's").drawing.encode_show(&mut encoder, &run.trace);
                (n, next, adds, draws) = (0, At::Row(0), of_new, true);
            }
        }
        let done = Arc::new(AtomicBool::new(false));
        self.queue.submit([encoder.finish()]);
        let (flag, thread) = (done.clone(), std::thread::current());
        self.queue.on_submitted_work_done(move || {
            flag.store(true, Ordering::Release);
            thread.unpark();
        });
        // (Counted now: what reads the samples or the image is sent after.)
        run.at = next;
        run.samples += adds as u32;
        run.frame = run.frame.wrapping_add(adds as u32);
        if draws {
            run.drawn += 1;
            run.redraw = false;
        }
        if run.whole()
            && let Some(params) = run.next.take()
        {
            (run.params, run.samples) = (params, 0);
        }
        let rows = match at {
            At::Row(y) => Some((y / run.unit(), run.coarse as usize)),
            At::Ink(y) => Some((y / GROUP, INK)),
            _ => None,
        };
        Sent { rows, n, since: Instant::now(), done }
    }

    /// The rain's drops over the image just drawn from `samples` samples.
    fn rain(&self, encoder: &mut wgpu::CommandEncoder, run: &Run, samples: u32) {
        if let Some(rain) = &run.rain {
            if run.coarse || run.redraw || Rain::due(samples) {
                rain.encode_drops(encoder, &run.trace);
            }
            rain.encode_over(encoder);
        }
    }

    /// The image written from the `samples` samples as they are.
    fn resolve(&self, encoder: &mut wgpu::CommandEncoder, run: &Run, samples: u32) {
        let [w, h, ..] = run.params.size;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("massif render image"), timestamp_writes: None });
        pass.set_pipeline(&self.filter);
        pass.set_bind_group(0, &run.filter[0], &[RESOLVE * DENOISE_STRIDE as u32]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        drop(pass);
        self.rain(encoder, run, samples);
    }

    /// Wait for a job to be done; false: it never will be. Asked now and
    /// then, never waited for inside wgpu, which would hold the interface's
    /// own frame up (showing it takes a lock such a wait keeps).
    fn wait(&self, sent: &Sent, last: Instant) -> bool {
        let since = sent.since.max(last);
        loop {
            if self.device.poll(wgpu::PollType::Poll).is_err() {
                return false;
            }
            if sent.done.load(Ordering::Acquire) {
                return true;
            }
            if since.elapsed() > Duration::from_secs(20) {
                return false;
            }
            std::thread::park_timeout(Duration::from_micros(250));
        }
    }
}

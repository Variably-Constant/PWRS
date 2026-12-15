//! `Get-Greeting` plus one cmdlet per output mode.

use pwrs::prelude::*;

/// Writes a greeting for each name.
///
/// Greets once by default; `-Count` repeats the greeting.
///
/// # Examples
/// Get-Greeting -Name World
/// 'Ada', 'Bob' | Get-Greeting
/// Get-Greeting -Name World -Count 3
#[cmdlet(verb = "Get", noun = "Greeting", output = ["System.String"])]
#[derive(Default)]
pub struct GetGreeting {
    /// Who to greet.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub name: String,
    /// How many times to greet.
    #[param(validate_range(1, 1000000000))]
    pub count: Option<i64>,
    /// Fail with a non-terminating error instead of greeting. The record
    /// has details in its exception's InnerException.
    #[param]
    pub fail: bool,
    /// Fail with a terminating error instead of greeting, with details
    /// the same way.
    #[param]
    pub terminate: bool,
    /// The .NET exception type the error of `-Fail` or `-Terminate`
    /// names, such as System.InvalidOperationException, which becomes
    /// the record's exception.
    #[param]
    pub exception: Option<String>,
    /// Panic instead of greeting.
    #[param]
    pub panic: bool,
}

impl Cmdlet for GetGreeting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.panic {
            panic!("requested panic for {}", self.name);
        }
        if self.fail || self.terminate {
            let switch = if self.terminate { "-Terminate" } else { "-Fail" };
            let mut refused = PsError::new(ErrorCategory::InvalidData, "GreetingRefused", format!("refusing to greet {}", self.name))
                .with_details(format!("the greeting to {} was refused because {switch} was given", self.name));
            if let Some(exception) = &self.exception {
                refused = refused.with_exception(exception.clone());
            }
            return Err(if self.terminate { refused.terminating() } else { refused });
        }
        pwrs::verbose!(ps, "greeting {}", self.name)?;
        for _ in 0..self.count.unwrap_or(1) {
            if ps.stopping() {
                break;
            }
            ps.write(["Hello, ", self.name.as_str(), "!"].concat())?;
        }
        Ok(())
    }
}

/// Writes each line piped in, blank ones included, as its number and
/// its length in characters: `3: 0` for a blank third line.
///
/// # Examples
/// Get-Content notes.txt | Measure-RustLine
/// 'a', '', 'bc' | Measure-RustLine
#[cmdlet(verb = "Measure", noun = "RustLine", output = ["System.String"])]
#[derive(Default)]
pub struct MeasureRustLine {
    /// The line; an empty one binds, as a blank line of a file does.
    #[param(mandatory, position = 0, value_from_pipeline, allow_empty_string)]
    pub input_object: String,
    /// Lines seen so far in this pipeline.
    lines: u64,
}

impl Cmdlet for MeasureRustLine {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.lines += 1;
        ps.write(format!("{}: {}", self.lines, self.input_object.chars().count()))
    }
}

/// A person record, copied into a CLR object on output.
#[psclass(name = "Hello.Person")]
#[derive(Default, Clone)]
pub struct Person {
    /// Display name.
    pub name: String,
    /// Age in years.
    pub age: i64,
    /// Free-form tags.
    pub tags: Vec<String>,
    /// Score, if there is one.
    pub score: Option<f64>,
    /// Whether the record is active.
    pub active: bool,
}

/// Builds a person record.
#[cmdlet(verb = "Get", noun = "Person", output = ["Hello.Person"])]
#[derive(Default)]
pub struct GetPerson {
    #[param(mandatory, position = 0)]
    pub name: String,
    #[param]
    pub age: Option<i64>,
    #[param]
    pub score: Option<f64>,
    #[param]
    pub tag: Vec<String>,
}

impl Cmdlet for GetPerson {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Person {
            name: self.name.clone(),
            age: self.age.unwrap_or(0),
            tags: std::mem::take(&mut self.tag),
            score: self.score,
            active: true,
        })
    }
}

/// A counter whose value lives in Rust until the object is disposed.
#[psclass(name = "Hello.Counter", mode = proxy)]
#[derive(Default, Clone)]
pub struct Counter {
    /// Label of the counter.
    pub label: String,
    /// Current value.
    pub value: i64,
    /// Every value `Advance` produced, in order.
    pub history: Vec<i64>,
}

/// Methods a script calls on a `Hello.Counter` object.
#[psmethods]
impl Counter {
    /// Adds `by` and returns the new value.
    pub fn advance(&mut self, by: i64) -> PsResult<i64> {
        self.value = match self.value.checked_add(by) {
            Some(v) => v,
            None => {
                return Err(PsError::new(ErrorCategory::InvalidOperation, "CounterOverflow", "the counter would overflow")
                    .with_details(format!("{} plus {by} is past {}", self.value, i64::MAX)))
            }
        };
        self.history.push(self.value);
        Ok(self.value)
    }

    /// Adds `by` for the operator `+` and takes it away for `-`, and
    /// returns the new value. The argument `operator` is named after a
    /// word C# reserves, which the shell writes as `@operator`.
    pub fn apply(&mut self, operator: String, by: i64) -> PsResult<i64> {
        match operator.as_str() {
            "+" => self.advance(by),
            "-" => {
                self.value = match self.value.checked_sub(by) {
                    Some(v) => v,
                    None => {
                        return Err(PsError::new(ErrorCategory::InvalidOperation, "CounterOverflow", "the counter would overflow")
                            .with_details(format!("{} minus {by} is past {}", self.value, i64::MIN)))
                    }
                };
                self.history.push(self.value);
                Ok(self.value)
            }
            other => Err(PsError::new(ErrorCategory::InvalidArgument, "CounterOperator", format!("the operator is + or -, not {other}"))),
        }
    }

    /// `prefix` (the label when absent), `=`, and the value.
    pub fn describe(&self, prefix: Option<String>) -> PsResult<String> {
        let prefix = match prefix {
            Some(p) => p,
            None => self.label.clone(),
        };
        Ok(format!("{prefix}={}", self.value))
    }

    /// Sets the value to zero and clears the history.
    pub fn reset(&mut self) -> PsResult<()> {
        self.value = 0;
        self.history.clear();
        Ok(())
    }

    /// Moves half of the value into a new counter labeled `label`,
    /// which is returned as its own proxy object.
    pub fn split(&mut self, label: String) -> PsResult<Counter> {
        let half = self.value / 2;
        self.value -= half;
        Ok(Counter { label, value: half, history: Vec::new() })
    }

    /// A counter labeled `label` starting at `start`. A script calls
    /// this as `[Hello.Counter]::new(label, start)`. A label containing
    /// `=` is refused, since `Parse` could not read `Describe`'s text of
    /// such a counter back.
    pub fn new(label: String, start: i64) -> PsResult<Counter> {
        if label.contains('=') {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "CounterLabel", format!("a counter's label cannot contain '=': {label}")));
        }
        Ok(Counter { label, value: start, history: Vec::new() })
    }

    /// A counter from `label=value` text, the form `Describe` writes.
    pub fn parse(text: String) -> PsResult<Counter> {
        let (label, value) = text
            .split_once('=')
            .ok_or_else(|| PsError::new(ErrorCategory::InvalidArgument, "CounterParse", format!("expected label=value, got {text}")))?;
        let value = value
            .trim()
            .parse::<i64>()
            .map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "CounterParse", format!("{value} is not a number: {e}")).with_details(format!("{e:?}")))?;
        Ok(Counter { label: label.trim().to_string(), value, history: Vec::new() })
    }

    /// The largest value a counter can have.
    pub fn limit() -> PsResult<i64> {
        Ok(i64::MAX)
    }

    /// Adds another counter's value, read back through its properties.
    pub fn absorb(&mut self, other: Counter) -> PsResult<i64> {
        self.advance(other.value)
    }

    /// Whether another counter has the same value, read back through
    /// its properties; the other counter may be this one.
    pub fn same_as(&self, other: Counter) -> PsResult<bool> {
        Ok(self.value == other.value)
    }
}

/// A stretch of a timeline: where it starts and how long it runs.
///
/// Copied, so every property read is a plain field of a CLR object and
/// nothing calls into Rust. A script still makes one without a
/// cmdlet, through the constructor below, and cannot make one of CLR
/// zeros by mistake: declaring `new` takes the parameterless
/// constructor C# would otherwise supply.
#[psclass(name = "Hello.Stretch")]
#[derive(Clone)]
pub struct Stretch {
    /// Where it starts.
    pub start: i64,
    /// How long it runs; `new` refuses a negative one.
    pub length: i64,
}

/// Not zeros, so a constructor starting from here is told apart from
/// one filling CLR zeros.
impl Default for Stretch {
    fn default() -> Self {
        Stretch { start: 0, length: 60 }
    }
}

/// Statics of `Hello.Stretch`. A copied class has no Rust value behind
/// its object, so everything declared here runs on the type.
#[psmethods]
impl Stretch {
    /// Makes a stretch. Each argument is optional and a left-out one
    /// takes its default, so `[Hello.Stretch]::new()` starts from
    /// `Default` and one `new` handles every arity. A negative length is
    /// refused, as an exception, since a constructor has no stream to
    /// warn on.
    pub fn new(start: Option<i64>, length: Option<i64>) -> PsResult<Self> {
        let mut made = Stretch::default();
        if let Some(start) = start {
            made.start = start;
        }
        if let Some(length) = length {
            if length < 0 {
                return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloStretchLength", format!("a stretch cannot run {length}")));
            }
            made.length = length;
        }
        Ok(made)
    }

    /// Reads `start+length`, the form the stretch is written in.
    pub fn parse(text: String) -> PsResult<Self> {
        let (start, length) = text
            .split_once('+')
            .ok_or_else(|| PsError::new(ErrorCategory::InvalidArgument, "HelloStretchText", format!("{text} is not start+length")))?;
        let number = |part: &str| {
            part.trim()
                .parse::<i64>()
                .map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloStretchText", format!("{part} is not a number: {e}")))
        };
        Stretch::new(Some(number(start)?), Some(number(length)?))
    }
}

/// A proxy whose tick count lives in Rust only: `Ticks` is not a
/// property and the object is not read back by value.
#[psclass(name = "Hello.Ticker", mode = proxy)]
#[derive(Default, Clone)]
pub struct Ticker {
    /// Label of the ticker.
    pub label: String,
    /// How wide the ticker counts, as a narrow integer.
    pub width: u32,
    /// The step, as a single-precision number.
    pub step: f32,
    /// A bound, when there is one.
    pub limit: Option<u16>,
    #[psfield(skip)]
    ticks: u64,
}

/// Methods a script calls on a `Hello.Ticker` object.
#[psmethods]
impl Ticker {
    /// Counts one tick and returns the count.
    pub fn tick(&mut self) -> PsResult<u64> {
        self.ticks += 1;
        Ok(self.ticks)
    }

    /// Adds every byte of `data` to the count and returns it.
    pub fn feed(&mut self, data: Vec<u8>) -> PsResult<u64> {
        self.ticks += data.iter().map(|&b| b as u64).sum::<u64>();
        Ok(self.ticks)
    }

    /// The width, as the narrow integer it is.
    pub fn narrow(&self) -> PsResult<u32> {
        Ok(self.width)
    }

    /// The step, as the single-precision number it is.
    pub fn ratio(&self) -> PsResult<f32> {
        Ok(self.step)
    }

    /// The bound, when there is one.
    pub fn bound(&self) -> PsResult<Option<u16>> {
        Ok(self.limit)
    }
}

/// Creates a ticker.
#[cmdlet(verb = "New", noun = "RustTicker", output = ["Hello.Ticker"], alias = ["nrtick"])]
#[derive(Default)]
pub struct NewRustTicker {
    #[param(mandatory, position = 0)]
    pub label: String,
    #[param]
    pub width: Option<u32>,
    #[param]
    pub limit: Option<u16>,
}

impl Cmdlet for NewRustTicker {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Ticker { label: self.label.clone(), width: self.width.unwrap_or(7), step: 0.5, limit: self.limit, ticks: 0 })
    }
}

/// Repeats `Text` until it is at least `Width` characters long, then
/// trims the result to exactly that many.
///
/// The synopsis above is one sentence written across two source
/// lines, and this paragraph is the description.
#[cmdlet(verb = "Expand", noun = "RustText", output = ["System.String"])]
#[derive(Default)]
pub struct ExpandRustText {
    #[param(mandatory, position = 0)]
    pub text: String,
    #[param(mandatory, validate_range(1, 4096))]
    pub width: i64,
}

impl Cmdlet for ExpandRustText {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.text.is_empty() {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "EmptyText", "the text is empty"));
        }
        let mut out = String::new();
        while out.chars().count() < self.width as usize {
            out.push_str(&self.text);
        }
        ps.write(out.chars().take(self.width as usize).collect::<String>())
    }
}

/// Streams values produced on a worker thread, reporting progress.
///
/// # Examples
/// Get-RustStream -Count 5
#[cmdlet(verb = "Get", noun = "RustStream", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustStream {
    /// How many values to produce.
    #[param(mandatory, position = 0, validate_range(1, 100000))]
    pub count: i64,
}

impl Cmdlet for GetRustStream {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let n = self.count;
        ps.progress(1, "Streaming", &format!("{n} values"), 0)?;
        ps.stream_from_thread(move |tx| {
            for i in 1..=n {
                if tx.send(i).is_err() {
                    break;
                }
            }
        })?;
        // A negative percent completes the progress record.
        ps.progress(1, "Streaming", "done", -1)
    }
}

/// Squares each of `1..Count` on a worker pool and writes the results.
///
/// Without `-AsReady` the results come back in input order; with it,
/// each is written as its worker finishes.
///
/// # Examples
/// Get-RustParallel -Count 8
/// Get-RustParallel -Count 8 -AsReady
#[cmdlet(verb = "Get", noun = "RustParallel", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustParallel {
    /// How many values to square.
    #[param(mandatory, position = 0, validate_range(1, 100000))]
    pub count: i64,
    /// Write each result as it finishes rather than in input order.
    #[param]
    pub as_ready: bool,
}

impl Cmdlet for GetRustParallel {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let order = if self.as_ready { Order::AsReady } else { Order::Input };
        ps.par_map((1..=self.count).collect::<Vec<i64>>(), order, |n| n * n)
    }
}

/// Writes a table script can read both ways and write neither.
///
/// # Examples
/// $t = Get-RustReadOnlyTable; $t.alpha; $t['alpha']
#[cmdlet(verb = "Get", noun = "RustReadOnlyTable")]
#[derive(Default)]
pub struct GetRustReadOnlyTable {
    /// Wrap an ordered source instead, to show the order survives.
    #[param]
    pub ordered: bool,
}

impl Cmdlet for GetRustReadOnlyTable {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.ordered {
            let src = PsType::from_name("System.Collections.Specialized.OrderedDictionary").new(&[])?;
            for (key, value) in [("z", 1i64), ("a", 2), ("m", 3)] {
                src.call("set_Item", &[key.into_ps()?, value.into_ps()?])?;
            }
            return ps.write(PsReadOnlyTable::over(&src)?);
        }
        let nested = PsHashtable::new()?;
        nested.set("n", 0i64.into_ps()?)?;
        let source = PsHashtable::new()?;
        source.set("alpha", 1i64.into_ps()?)?;
        source.set("beta", "two".into_ps()?)?;
        source.set("inner", nested.0)?;
        ps.write(PsReadOnlyTable::over(&source.0)?)
    }
}

/// Adds `1..Count` on a worker pool and writes the total.
///
/// # Examples
/// Measure-RustParallel -Count 100
#[cmdlet(verb = "Measure", noun = "RustParallel", output = ["System.Int64"])]
#[derive(Default)]
pub struct MeasureRustParallel {
    /// How many values to add.
    #[param(mandatory, position = 0, validate_range(1, 100000))]
    pub count: i64,
}

impl Cmdlet for MeasureRustParallel {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        // The workers reach the total through an atomic rather than a
        // lock, and nothing is written from them: the sum is put on
        // the pipeline here, on the thread that may.
        let total = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(0));
        let adding = std::sync::Arc::clone(&total);
        ps.par_for_each((1..=self.count).collect::<Vec<i64>>(), move |n| {
            adding.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        })?;
        ps.write(total.load(std::sync::atomic::Ordering::Relaxed))
    }
}

/// Writes one progress record with every field the command is given:
/// a record left without `-Percent` shows no percentage and is still
/// processing, and only `-Completed` ends the activity.
///
/// # Examples
/// Write-RustProgress -Id 2 -ParentId 1 -Activity Copying -Status '3 of 40 files' -CurrentOperation notes.txt -Percent 7 -SecondsRemaining 95
/// Write-RustProgress -Id 3 -Activity Scanning -Status 'counting files'
/// Write-RustProgress -Id 2 -Activity Copying -Status done -Completed
#[cmdlet(verb = "Write", noun = "RustProgress")]
#[derive(Default)]
pub struct WriteRustProgress {
    /// The activity the record updates.
    #[param(mandatory)]
    pub id: i32,
    /// The activity this one is nested under.
    #[param]
    pub parent_id: Option<i32>,
    /// What is being done.
    #[param(mandatory)]
    pub activity: String,
    /// Where it stands.
    #[param(mandatory)]
    pub status: String,
    /// The step under way.
    #[param]
    pub current_operation: Option<String>,
    /// How far along, 0 to 100; negative shows no percentage.
    #[param]
    pub percent: Option<i32>,
    /// An estimate of the seconds left.
    #[param]
    pub seconds_remaining: Option<i32>,
    /// Make this the record that ends the activity.
    #[param]
    pub completed: bool,
}

impl Cmdlet for WriteRustProgress {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let mut record = Progress::new(self.id, self.activity.clone(), self.status.clone());
        if let Some(parent) = self.parent_id {
            record = record.with_parent(parent);
        }
        if let Some(operation) = &self.current_operation {
            record = record.with_current_operation(operation.clone());
        }
        if let Some(percent) = self.percent {
            record = record.with_percent(percent);
        }
        if let Some(seconds) = self.seconds_remaining {
            record = record.with_seconds_remaining(seconds);
        }
        if self.completed {
            record = record.completed();
        }
        ps.write_progress(&record)
    }
}

/// Writes from a worker thread to every stream through one `Worker`,
/// in this order: the output 1, a warning, verbose, debug and
/// information text, an error, a progress record for activity 2, and
/// the output 2. The texts all begin "from the worker".
///
/// With `-Terminating` the error is terminating, so the command ends
/// there. With `-ProgressRecords n` the worker first sends `n` progress
/// records for activity 1 as fast as it can, `n` of `n` at 100 percent
/// last; of the records waiting together only the latest is written.
///
/// # Examples
/// Invoke-RustWorker *>&1
/// Invoke-RustWorker -ProgressRecords 10000
#[cmdlet(verb = "Invoke", noun = "RustWorker", output = ["System.Int64"])]
#[derive(Default)]
pub struct InvokeRustWorker {
    /// Make the error terminating, which ends the command.
    #[param]
    pub terminating: bool,
    /// Progress records to send for activity 1 before the rest.
    #[param]
    pub progress_records: u32,
}

impl Cmdlet for InvokeRustWorker {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let terminating = self.terminating;
        let records = self.progress_records;
        ps.stream_from_worker(move |w: Worker<i64>| {
            for n in 1..=records {
                let percent = (u64::from(n) * 100 / u64::from(records)) as i32;
                if !w.write_progress(Progress::new(1, "Sending", format!("{n} of {records}")).with_percent(percent)) {
                    return;
                }
            }
            w.write(1);
            w.warning("from the worker: warning");
            w.verbose("from the worker: verbose");
            w.debug("from the worker: debug");
            w.information("from the worker: information");
            let error = PsError::new(ErrorCategory::InvalidData, "WorkerError", "from the worker: error");
            w.write_error(if terminating { error.terminating() } else { error });
            w.write_progress(Progress::new(2, "Working", "from the worker").with_percent(50));
            w.write(2);
        })
    }
}

/// How many items `Invoke-RustParallelWork` has started, how many are
/// running now, and the most that ran at once, since the last
/// `Get-RustParallelStats -Reset`.
static PARALLEL_STARTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PARALLEL_RUNNING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PARALLEL_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One item of `Invoke-RustParallelWork`: counted, then waiting out
/// `sleep` in 5 ms steps, returning early once its worker should stop.
fn parallel_item(n: i64, sleep: std::time::Duration, w: &Worker) -> i64 {
    use std::sync::atomic::Ordering::SeqCst;
    PARALLEL_STARTED.fetch_add(1, SeqCst);
    let running = PARALLEL_RUNNING.fetch_add(1, SeqCst) + 1;
    PARALLEL_PEAK.fetch_max(running, SeqCst);
    w.verbose(format!("item {n} started"));
    let until = std::time::Instant::now() + sleep;
    while std::time::Instant::now() < until && !w.stopping() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    PARALLEL_RUNNING.fetch_sub(1, SeqCst);
    n
}

/// Runs `1..Count` across the worker pool, each item taking `-SleepMs`
/// unless its worker is told to stop first, and announcing itself on
/// the verbose stream as it starts. `-Workers` runs at most that many
/// at once; `-Map` maps the items with `par_map_with` and writes each
/// back in input order, where without it they only run, through
/// `par_for_each_with`. `Get-RustParallelStats` reads how many started
/// and the most that ran at once.
///
/// # Examples
/// Get-RustParallelStats -Reset; Invoke-RustParallelWork 12 -Workers 3 -SleepMs 30; Get-RustParallelStats
/// Invoke-RustParallelWork 8 -Map -SleepMs 10
#[cmdlet(verb = "Invoke", noun = "RustParallelWork", output = ["System.Int64"])]
#[derive(Default)]
pub struct InvokeRustParallelWork {
    /// How many items to run.
    #[param(mandatory, position = 0, validate_range(1, 100000))]
    pub count: i64,
    /// The most items that run at once.
    #[param]
    pub workers: Option<u32>,
    /// How long each item takes, in milliseconds.
    #[param]
    pub sleep_ms: u32,
    /// Map the items and write them back in input order.
    #[param]
    pub map: bool,
}

impl Cmdlet for InvokeRustParallelWork {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let items: Vec<i64> = (1..=self.count).collect();
        let sleep = std::time::Duration::from_millis(u64::from(self.sleep_ms));
        match (self.workers, self.map) {
            (Some(count), true) => ps.workers(count as usize)?.par_map_with(items, Order::Input, move |n, w| parallel_item(n, sleep, w)),
            (Some(count), false) => ps.workers(count as usize)?.par_for_each_with(items, move |n, w| {
                parallel_item(n, sleep, w);
            }),
            (None, true) => ps.par_map_with(items, Order::Input, move |n, w| parallel_item(n, sleep, w)),
            (None, false) => ps.par_for_each_with(items, move |n, w| {
                parallel_item(n, sleep, w);
            }),
        }
    }
}

/// What `Invoke-RustParallelWork` has done since the last reset: a
/// table with `Started`, the items begun, and `Peak`, the most that
/// ran at once. `-Reset` sets both back to zero and writes nothing.
///
/// # Examples
/// Get-RustParallelStats
/// Get-RustParallelStats -Reset
#[cmdlet(verb = "Get", noun = "RustParallelStats", output = ["System.Collections.Hashtable"])]
#[derive(Default)]
pub struct GetRustParallelStats {
    /// Set the counts back to zero.
    #[param]
    pub reset: bool,
}

impl Cmdlet for GetRustParallelStats {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        use std::sync::atomic::Ordering::SeqCst;
        if self.reset {
            PARALLEL_STARTED.store(0, SeqCst);
            PARALLEL_PEAK.store(0, SeqCst);
            return Ok(());
        }
        let stats = PsHashtable::new()?;
        stats.set("Started", (PARALLEL_STARTED.load(SeqCst) as i64).into_ps()?)?;
        stats.set("Peak", (PARALLEL_PEAK.load(SeqCst) as i64).into_ps()?)?;
        ps.write(stats.0)
    }
}

/// A rectangle drawn in text. Its default view is the drawing its
/// `Draw` method returns; Format-Table and Format-List show its
/// properties.
#[psclass(name = "Hello.Frame", mode = proxy, view = draw)]
#[derive(Default, Clone)]
pub struct Frame {
    /// Columns inside the border.
    pub width: u32,
    /// Rows inside the border.
    pub height: u32,
    /// Draw the border in green, with ANSI escape sequences.
    pub color: bool,
}

/// Methods a script calls on a `Hello.Frame` object.
#[psmethods]
impl Frame {
    /// The frame: `+` at the corners, `-` along the top and bottom and
    /// `|` down the sides, one line per row, joined by newlines.
    pub fn draw(&self) -> PsResult<String> {
        let bar = format!("+{}+", "-".repeat(self.width as usize));
        let side = format!("|{}|", " ".repeat(self.width as usize));
        let mut lines = vec![bar.clone()];
        lines.extend(std::iter::repeat_n(side, self.height as usize));
        lines.push(bar);
        let drawing = lines.join("\n");
        Ok(if self.color { format!("\u{1b}[32m{drawing}\u{1b}[0m") } else { drawing })
    }
}

/// Writes a `Hello.Frame`, a proxy class whose default view is the text
/// its `Draw` method returns.
///
/// # Examples
/// New-RustFrame 4 2
/// New-RustFrame 4 2 -Color
/// New-RustFrame 4 2 | Format-Table
#[cmdlet(verb = "New", noun = "RustFrame", output = ["Hello.Frame"])]
#[derive(Default)]
pub struct NewRustFrame {
    /// Columns inside the border.
    #[param(mandatory, position = 0)]
    pub width: u32,
    /// Rows inside the border.
    #[param(mandatory, position = 1)]
    pub height: u32,
    /// Draw the border in green.
    #[param]
    pub color: bool,
}

impl Cmdlet for NewRustFrame {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Frame { width: self.width, height: self.height, color: self.color })
    }
}

/// A point, whose `ToString()` is `(X, Y)`, so it reads as that wherever
/// PowerShell prints it inside another object.
#[psclass(name = "Hello.Point", show = "({X}, {Y})")]
#[derive(Default, Clone)]
pub struct Point {
    /// Across.
    pub x: i64,
    /// Down.
    pub y: i64,
}

/// Two points, each printed by the text it declares.
#[psclass(name = "Hello.Segment")]
#[derive(Default, Clone)]
pub struct Segment {
    /// Where the segment starts.
    pub start: Point,
    /// Where it ends.
    pub end: Point,
}

/// Writes a `Hello.Segment` from `(X1, Y1)` to `(X2, Y2)`; its points
/// print as `(X, Y)`.
///
/// # Examples
/// New-RustSegment 1 2 3 4
/// New-RustSegment 1 2 3 4 | Format-List
#[cmdlet(verb = "New", noun = "RustSegment", output = ["Hello.Segment"])]
#[derive(Default)]
pub struct NewRustSegment {
    /// Where it starts, across.
    #[param(mandatory, position = 0)]
    pub x1: i64,
    /// Where it starts, down.
    #[param(mandatory, position = 1)]
    pub y1: i64,
    /// Where it ends, across.
    #[param(mandatory, position = 2)]
    pub x2: i64,
    /// Where it ends, down.
    #[param(mandatory, position = 3)]
    pub y2: i64,
}

impl Cmdlet for NewRustSegment {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Segment { start: Point { x: self.x1, y: self.y1 }, end: Point { x: self.x2, y: self.y2 } })
    }
}

/// A finished job, with seven properties. Its default view is a table of
/// the three it names; Format-List shows all seven.
#[psclass(name = "Hello.Job", columns = ["Name", "Done", "Failed"])]
#[derive(Default, Clone)]
pub struct Job {
    /// What the job is called.
    pub name: String,
    /// Items it was given.
    pub items: i64,
    /// Items that finished.
    pub done: i64,
    /// Items that failed.
    pub failed: i64,
    /// Milliseconds it ran, three per item.
    pub elapsed_ms: i64,
    /// Threads it ran on.
    pub workers: i32,
    /// The queue it ran from.
    pub queue: String,
}

/// Writes a `Hello.Job` of `Items` items, `Failed` of which failed; it
/// shows as a table of its Name, Done and Failed.
///
/// # Examples
/// New-RustJob nightly 10 -Failed 2
/// New-RustJob nightly 10 -Failed 2 | Format-List
#[cmdlet(verb = "New", noun = "RustJob", output = ["Hello.Job"])]
#[derive(Default)]
pub struct NewRustJob {
    /// What the job is called.
    #[param(mandatory, position = 0)]
    pub name: String,
    /// Items it was given.
    #[param(mandatory, position = 1)]
    pub items: i64,
    /// Items that failed, at most `Items`.
    #[param]
    pub failed: i64,
}

impl Cmdlet for NewRustJob {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let failed = self.failed.clamp(0, self.items.max(0));
        ps.write(Job {
            name: self.name.clone(),
            items: self.items,
            done: self.items - failed,
            failed,
            elapsed_ms: self.items * 3,
            workers: 4,
            queue: "default".to_string(),
        })
    }
}

/// `index` as a position in `0..length`, or the error naming both.
fn position(index: i32, length: usize) -> PsResult<usize> {
    match usize::try_from(index) {
        Ok(i) if i < length => Ok(i),
        Ok(_) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloIndex", format!("index {index} is past the {length} elements"))),
        Err(e) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloIndex", format!("index {index} is before the first element: {e}"))),
    }
}

/// An arithmetic sequence read as a list: element `i` is `Start + i *
/// Step`, computed when it is read, the way a strided view reads every
/// `Step`th element of memory without storing them.
#[psclass(name = "Hello.Steps", mode = proxy, count = element_count, item = at)]
#[derive(Clone)]
pub struct Steps {
    /// The first element.
    pub start: i64,
    /// What each element adds to the one before it.
    pub step: i64,
    /// How many elements there are.
    pub size: i32,
}

/// Methods a script calls on a `Hello.Steps` object.
#[psmethods]
impl Steps {
    /// `size` elements from `start`, `step` apart.
    pub fn new(start: i64, step: i64, size: i32) -> PsResult<Steps> {
        if size < 0 {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloSize", format!("a sequence has 0 or more elements, not {size}")));
        }
        Ok(Steps { start, step, size })
    }

    /// The number of elements.
    pub fn element_count(&self) -> PsResult<i32> {
        Ok(self.size)
    }

    /// The element at `index`, counted from 0.
    pub fn at(&self, index: i32) -> PsResult<i64> {
        let i = position(index, self.size as usize)?;
        Ok(self.start + i as i64 * self.step)
    }
}

/// A row of numbers read and written as a list of a fixed size.
#[psclass(name = "Hello.Cells", mode = proxy, count = cell_count, item = cell, set_item = set_cell)]
#[derive(Clone)]
pub struct Cells {
    #[psfield(skip)]
    values: Vec<i64>,
}

/// Methods a script calls on a `Hello.Cells` object.
#[psmethods]
impl Cells {
    /// `size` cells, each 0.
    pub fn new(size: i32) -> PsResult<Cells> {
        match usize::try_from(size) {
            Ok(n) => Ok(Cells { values: vec![0; n] }),
            Err(e) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloSize", format!("a row has 0 or more cells, not {size}: {e}"))),
        }
    }

    /// The number of cells.
    pub fn cell_count(&self) -> PsResult<i32> {
        Ok(self.values.len() as i32)
    }

    /// The cell at `index`, counted from 0.
    pub fn cell(&self, index: i32) -> PsResult<i64> {
        Ok(self.values[position(index, self.values.len())?])
    }

    /// Sets the cell at `index` to `value`.
    pub fn set_cell(&mut self, index: i32, value: i64) -> PsResult<()> {
        let i = position(index, self.values.len())?;
        self.values[i] = value;
        Ok(())
    }
}

/// A stream counting down to 1: each number is read once, so a second
/// enumeration goes on from where the first stopped.
#[psclass(name = "Hello.Countdown", mode = proxy, next = take)]
#[derive(Clone)]
pub struct Countdown {
    /// The number the stream returns next, 0 once it has ended.
    pub left: i64,
}

/// Methods a script calls on a `Hello.Countdown` object.
#[psmethods]
impl Countdown {
    /// A countdown from `from`.
    pub fn new(from: i64) -> PsResult<Countdown> {
        Ok(Countdown { left: from.max(0) })
    }

    /// The next number, or nothing once the stream has ended.
    pub fn take(&mut self) -> PsResult<Option<i64>> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        Ok(Some(self.left + 1))
    }
}

/// A release number, ordered and compared part by part, so `-lt`,
/// `Sort-Object`, `-eq` and a hashtable keyed by it all go by its value.
#[psclass(name = "Hello.Release", mode = proxy, compare = order, equals = same_as, hash = hash_code)]
#[derive(Clone)]
pub struct Release {
    /// The major part.
    pub major: i32,
    /// The minor part.
    pub minor: i32,
    /// The patch part.
    pub patch: i32,
}

/// Methods a script calls on a `Hello.Release` object.
#[psmethods]
impl Release {
    /// The release `major`.`minor`.`patch`.
    pub fn new(major: i32, minor: i32, patch: i32) -> PsResult<Release> {
        Ok(Release { major, minor, patch })
    }

    /// Less than 0, 0 or more than 0 as this release comes before,
    /// with or after `other`.
    pub fn order(&self, other: &Self) -> PsResult<i32> {
        Ok(self.parts().cmp(&other.parts()) as i32)
    }

    /// Whether `other` is the same release.
    pub fn same_as(&self, other: &Self) -> PsResult<bool> {
        Ok(self.parts() == other.parts())
    }

    /// A hash of the three parts.
    pub fn hash_code(&self) -> PsResult<i64> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.parts().hash(&mut hasher);
        Ok(hasher.finish() as i64)
    }

    fn parts(&self) -> (i32, i32, i32) {
        (self.major, self.minor, self.patch)
    }
}

/// `System.IO.SeekOrigin`, which the runtime already declares, mapped
/// onto a Rust enum for `Hello.ByteStream`'s `Seek`.
#[psenum(clr = "System.IO.SeekOrigin")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Origin {
    /// From the start of the stream.
    #[default]
    Begin = 0,
    /// From the stream's position.
    Current = 1,
    /// From the end of the stream.
    End = 2,
}

/// A `System.IO.Stream` over bytes Rust has. .NET's own code reads and
/// writes it as any other stream: a `StreamReader` reads it to the end,
/// and `CopyTo` copies it into another stream. Each member it overrides
/// is a Rust method below.
#[psclass(name = "Hello.ByteStream", mode = proxy, base = "System.IO.Stream")]
#[derive(Clone, Default)]
pub struct ByteStream {
    #[psfield(skip)]
    bytes: Vec<u8>,
    #[psfield(skip)]
    at: usize,
}

/// The `count` elements of an array of `len` starting at `offset`, as a
/// stream's `Read` and `Write` name them.
fn window(len: usize, offset: i32, count: i32) -> PsResult<(usize, usize)> {
    let start = usize::try_from(offset).map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloWindow", format!("an offset of {offset}: {e}")))?;
    let n = usize::try_from(count).map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloWindow", format!("a count of {count}: {e}")))?;
    match start.checked_add(n) {
        Some(end) if end <= len => Ok((start, n)),
        _beyond => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloWindow", format!("{count} bytes from {offset} are outside an array of {len}"))),
    }
}

/// Methods a script calls on a `Hello.ByteStream` object, and the
/// members of `System.IO.Stream` they back.
#[psmethods]
impl ByteStream {
    /// A stream over the UTF-8 bytes of `text`, at its start.
    pub fn new(text: String) -> PsResult<ByteStream> {
        Ok(ByteStream { bytes: text.into_bytes(), at: 0 })
    }

    #[member = "CanRead"]
    pub fn can_read(&self) -> PsResult<bool> {
        Ok(true)
    }

    #[member = "CanSeek"]
    pub fn can_seek(&self) -> PsResult<bool> {
        Ok(true)
    }

    #[member = "CanWrite"]
    pub fn can_write(&self) -> PsResult<bool> {
        Ok(true)
    }

    #[member = "Length"]
    pub fn length(&self) -> PsResult<i64> {
        Ok(self.bytes.len() as i64)
    }

    #[member = "Position"]
    pub fn position(&self) -> PsResult<i64> {
        Ok(self.at as i64)
    }

    #[member = "Position"]
    pub fn set_position(&mut self, value: i64) -> PsResult<()> {
        self.at = usize::try_from(value).map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloPosition", format!("a position of {value}: {e}")))?;
        Ok(())
    }

    #[member = "Flush"]
    pub fn flush(&mut self) -> PsResult<()> {
        Ok(())
    }

    /// Reads up to `count` bytes into the caller's own `buffer`, from
    /// `offset`, and returns how many it read.
    #[member = "Read"]
    pub fn read(&mut self, mut buffer: PsArrayMut<u8>, offset: i32, count: i32) -> PsResult<i32> {
        let mut view = buffer.pin()?;
        let (start, n) = window(view.len(), offset, count)?;
        let n = n.min(self.bytes.len().saturating_sub(self.at));
        view[start..start + n].copy_from_slice(&self.bytes[self.at..self.at + n]);
        self.at += n;
        Ok(n as i32)
    }

    /// Writes `count` bytes of `buffer`, from `offset`, at the position.
    #[member = "Write"]
    pub fn write(&mut self, mut buffer: PsArrayMut<u8>, offset: i32, count: i32) -> PsResult<()> {
        let view = buffer.pin()?;
        let (start, n) = window(view.len(), offset, count)?;
        let end = self.at + n;
        if end > self.bytes.len() {
            self.bytes.try_reserve(end - self.bytes.len())?;
            self.bytes.resize(end, 0);
        }
        self.bytes[self.at..end].copy_from_slice(&view[start..start + n]);
        self.at = end;
        Ok(())
    }

    /// Moves the position `offset` bytes from `origin`, and returns it.
    #[member = "Seek"]
    pub fn seek(&mut self, offset: i64, origin: Origin) -> PsResult<i64> {
        let from = match origin {
            Origin::Begin => 0,
            Origin::Current => self.at as i64,
            Origin::End => self.bytes.len() as i64,
        };
        match from.checked_add(offset) {
            Some(to) if to >= 0 => {
                self.at = to as usize;
                Ok(to)
            }
            _before_the_start => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloSeek", format!("{offset} bytes from {origin:?} is before the start of the stream"))),
        }
    }

    /// Makes the stream `value` bytes long.
    #[member = "SetLength"]
    pub fn set_length(&mut self, value: i64) -> PsResult<()> {
        let n = usize::try_from(value).map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloLength", format!("a length of {value}: {e}")))?;
        if n > self.bytes.len() {
            self.bytes.try_reserve(n - self.bytes.len())?;
        }
        self.bytes.resize(n, 0);
        Ok(())
    }

    /// The stream's bytes, read as UTF-8 text.
    pub fn text(&self) -> PsResult<String> {
        Ok(String::from_utf8_lossy(&self.bytes).into_owned())
    }

    /// Copies as many bytes as both arrays have from `from` into `to`, the
    /// caller's own arrays, and returns how many. One array given as both
    /// is refused, since its bytes would be read and written through two
    /// views at once.
    pub fn copy_bytes(mut from: PsArrayMut<u8>, mut to: PsArrayMut<u8>) -> PsResult<i32> {
        let source = from.pin()?;
        let mut target = to.pin()?;
        let n = source.len().min(target.len());
        target[..n].copy_from_slice(&source[..n]);
        Ok(n as i32)
    }
}

/// A fraction that .NET formats as it formats a number: `-f` with a
/// format such as `F2` or `P0` calls its `IFormattable.ToString`, which
/// is the Rust method `format`. An integer converts to one implicitly,
/// through `from_integer`, and one converts to a double explicitly,
/// through `to_double`.
#[psclass(name = "Hello.Fraction", mode = proxy, implements = ["System.IFormattable"], implicit = [from_integer], explicit = [to_double])]
#[derive(Clone)]
pub struct Fraction {
    /// The number above the line.
    pub numerator: i64,
    /// The number below it, never 0.
    pub denominator: i64,
}

/// Methods a script calls on a `Hello.Fraction` object.
#[psmethods]
impl Fraction {
    /// `numerator` over `denominator`, which is not 0.
    pub fn new(numerator: i64, denominator: i64) -> PsResult<Fraction> {
        if denominator == 0 {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloFraction", "a fraction's denominator is not 0"));
        }
        Ok(Fraction { numerator, denominator })
    }

    /// `value` over 1. An `int`, the type of a script's integer literals,
    /// since PowerShell finds a conversion by the value's exact type.
    pub fn from_integer(value: i32) -> PsResult<Fraction> {
        Ok(Fraction { numerator: i64::from(value), denominator: 1 })
    }

    /// The fraction's value as a double.
    pub fn to_double(&self) -> PsResult<f64> {
        Ok(self.numerator as f64 / self.denominator as f64)
    }

    /// The fraction as `format` says: `F` or `N` and a count of decimals,
    /// 2 when none is given, for the number; `P` and a count for a
    /// percent; and `R`, `G` or no format for numerator/denominator.
    #[member = "ToString"]
    pub fn format(&self, format: Option<String>, _provider: Option<PsObject>) -> PsResult<String> {
        let format = match format {
            Some(format) => format,
            // .NET passes no format for a plain conversion to text, and
            // no format means the general one.
            None => "G".to_string(),
        };
        let mut chars = format.chars();
        let kind = chars.next();
        let rest = chars.as_str();
        let decimals = || -> PsResult<usize> {
            if rest.is_empty() {
                return Ok(2);
            }
            rest.parse::<usize>().map_err(|e| PsError::new(ErrorCategory::InvalidArgument, "HelloFormat", format!("the format {format:?} gives {rest:?} as its count of decimals: {e}")))
        };
        let value = self.numerator as f64 / self.denominator as f64;
        match kind {
            None | Some('R' | 'r' | 'G' | 'g') => Ok(format!("{}/{}", self.numerator, self.denominator)),
            Some('F' | 'f' | 'N' | 'n') => {
                let d = decimals()?;
                Ok(format!("{value:.d$}"))
            }
            Some('P' | 'p') => {
                let d = decimals()?;
                Ok(format!("{:.d$}%", value * 100.0))
            }
            Some(other) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloFormat", format!("a fraction has no format {other}"))),
        }
    }

    /// The fraction as numerator/denominator, as `ToString()` shows it.
    #[member = "System.Object.ToString"]
    pub fn show(&self) -> PsResult<String> {
        Ok(format!("{}/{}", self.numerator, self.denominator))
    }
}

/// An `IComparer` that orders numbers from the largest down, which
/// `[Array]::Sort` takes, and counts the comparisons it makes.
#[psclass(name = "Hello.Descending", mode = proxy, implements = ["System.Collections.IComparer"])]
#[derive(Clone, Default)]
pub struct Descending {
    /// How many pairs this has compared.
    pub compared: i64,
}

/// Methods a script calls on a `Hello.Descending` object.
#[psmethods]
impl Descending {
    /// A comparer that has compared nothing yet.
    pub fn new() -> PsResult<Descending> {
        Ok(Descending::default())
    }

    /// More than 0 when `x` is the smaller number, so it sorts after `y`.
    #[member = "Compare"]
    pub fn compare(&mut self, x: PsObject, y: PsObject) -> PsResult<i32> {
        self.compared += 1;
        let (x, y) = (f64::from_ps(&x)?, f64::from_ps(&y)?);
        Ok(y.total_cmp(&x) as i32)
    }
}

/// Whole numbers by name, which .NET reads as an
/// `IDictionary<string, long>`. `TryGetValue` is backed by a method
/// returning an Option, and the four members taking a
/// `KeyValuePair<string, long>` throw NotSupportedException, as the stubs
/// name them. The indexer and `Add` fail with the exceptions a .NET
/// dictionary throws, KeyNotFoundException and ArgumentException.
#[psclass(
    name = "Hello.Ledger",
    mode = proxy,
    implements = ["System.Collections.Generic.IDictionary<string, long>"],
    stubs = ["Add", "Remove", "Contains", "CopyTo"]
)]
#[derive(Clone, Default)]
pub struct Ledger {
    #[psfield(skip)]
    entries: std::collections::BTreeMap<String, i64>,
}

/// Methods backing a `Hello.Ledger`'s dictionary members.
#[psmethods]
impl Ledger {
    /// A ledger with no entries.
    pub fn new() -> PsResult<Ledger> {
        Ok(Ledger::default())
    }

    /// The number named `key`, failing with a KeyNotFoundException for a
    /// name with none, as a .NET dictionary's indexer does.
    #[member = "Item"]
    pub fn get(&self, key: String) -> PsResult<i64> {
        match self.entries.get(&key) {
            Some(value) => Ok(*value),
            None => Err(PsError::new(ErrorCategory::ObjectNotFound, "HelloLedgerKey", format!("the ledger has no entry {key:?}"))
                .with_exception("System.Collections.Generic.KeyNotFoundException")),
        }
    }

    /// Sets the number named `key`, adding the name when it has none.
    #[member = "Item"]
    pub fn set(&mut self, key: String, value: i64) -> PsResult<()> {
        self.entries.insert(key, value);
        Ok(())
    }

    /// Adds `value` under `key`, failing with an ArgumentException for a
    /// name that has one, as a .NET dictionary's Add does.
    #[member = "Add"]
    pub fn add(&mut self, key: String, value: i64) -> PsResult<()> {
        if self.entries.contains_key(&key) {
            return Err(PsError::new(ErrorCategory::ResourceExists, "HelloLedgerKey", format!("the ledger has an entry {key:?} already"))
                .with_exception("System.ArgumentException"));
        }
        self.entries.insert(key, value);
        Ok(())
    }

    /// Whether `key` names a number.
    #[member = "ContainsKey"]
    pub fn contains_key(&self, key: String) -> PsResult<bool> {
        Ok(self.entries.contains_key(&key))
    }

    /// Removes the number named `key`, returning whether there was one.
    #[member = "Remove"]
    pub fn remove(&mut self, key: String) -> PsResult<bool> {
        Ok(self.entries.remove(&key).is_some())
    }

    /// The number named `key`, or None, which `TryGetValue` returns as
    /// false with its out argument 0.
    #[member = "TryGetValue"]
    pub fn try_get(&self, key: String) -> PsResult<Option<i64>> {
        Ok(self.entries.get(&key).copied())
    }

    /// How many names have a number.
    #[member = "Count"]
    pub fn count(&self) -> PsResult<i32> {
        i32::try_from(self.entries.len()).map_err(|e| PsError::new(ErrorCategory::LimitsExceeded, "HelloLedgerCount", format!("the ledger's count does not fit an int: {e}")))
    }

    /// False: a ledger takes entries.
    #[member = "IsReadOnly"]
    pub fn read_only(&self) -> PsResult<bool> {
        Ok(false)
    }

    /// Removes every entry.
    #[member = "Clear"]
    pub fn clear(&mut self) -> PsResult<()> {
        self.entries.clear();
        Ok(())
    }

    /// The names, in order, as a `string[]`.
    #[member = "Keys"]
    pub fn keys(&self) -> PsResult<PsObject> {
        self.entries.keys().cloned().collect::<Vec<String>>().into_ps()
    }

    /// The numbers, in their names' order, as a `long[]`.
    #[member = "Values"]
    pub fn values(&self) -> PsResult<PsObject> {
        self.entries.values().copied().collect::<Vec<i64>>().into_ps()
    }

    /// The entries in name order, as `KeyValuePair<string, long>`s.
    #[member = "IEnumerable<KeyValuePair<string,long>>.GetEnumerator"]
    pub fn entries(&self) -> PsResult<PsObject> {
        self.copy()?.call("GetEnumerator", &[])
    }

    /// The same, for a caller enumerating through `IEnumerable`, as a
    /// pipeline does.
    #[member = "System.Collections.IEnumerable.GetEnumerator"]
    pub fn entries_untyped(&self) -> PsResult<PsObject> {
        self.copy()?.call("GetEnumerator", &[])
    }
}

impl Ledger {
    /// The entries copied into a .NET `Dictionary[string,long]`, which
    /// enumerates them in the order added: name order.
    fn copy(&self) -> PsResult<PsObject> {
        let copy = PsType::from_name("System.Collections.Generic.Dictionary[string,long]").new(&[])?;
        for (key, value) in &self.entries {
            copy.call("Add", &[key.clone().into_ps()?, value.into_ps()?])?;
        }
        Ok(copy)
    }
}

/// A `System.Reflection.Binder` that reverses a call's arguments: Rust
/// takes `BindToMethod`'s and `ReorderArgumentArray`'s ref argument as
/// `&mut`, and returns `BindToMethod`'s out argument after its result. The
/// members it does not back throw NotSupportedException, as its stubs name
/// them.
#[psclass(
    name = "Hello.ReverseBinder",
    mode = proxy,
    base = "System.Reflection.Binder",
    stubs = ["BindToField", "ChangeType", "SelectMethod", "SelectProperty"]
)]
#[derive(Clone, Default)]
pub struct ReverseBinder {
    /// How many argument arrays `BindToMethod` has reversed.
    pub reversed: i64,
}

/// Methods backing a `Hello.ReverseBinder`'s members.
#[psmethods]
impl ReverseBinder {
    /// A binder that has reversed nothing yet.
    pub fn new() -> PsResult<ReverseBinder> {
        Ok(ReverseBinder::default())
    }

    /// The first of `candidates`, with `args` reversed, and the count of
    /// the arguments as the state `ReorderArgumentArray` is given back.
    #[member = "BindToMethod"]
    pub fn bind(&mut self, _flags: PsObject, candidates: PsObject, args: &mut PsObject, _modifiers: PsObject, _culture: PsObject, _names: PsObject) -> PsResult<(PsObject, PsObject)> {
        let mut values = Vec::<PsObject>::from_ps(args)?;
        values.reverse();
        let count = values.len() as i64;
        *args = PsArray(values).into_ps()?;
        self.reversed += 1;
        let first = match Vec::<PsObject>::from_ps(&candidates)?.into_iter().next() {
            Some(first) => first,
            None => PsObject::null(),
        };
        Ok((first, count.into_ps()?))
    }

    /// Reverses `args` back into the order the caller gave.
    #[member = "ReorderArgumentArray"]
    pub fn reorder(&mut self, args: &mut PsObject, _state: PsObject) -> PsResult<()> {
        let mut values = Vec::<PsObject>::from_ps(args)?;
        values.reverse();
        *args = PsArray(values).into_ps()?;
        Ok(())
    }
}

/// An `IQueryProvider` that executes a constant expression to its value.
/// Its generic `Execute<TResult>` is backed by a Rust method taking the
/// type arguments by name and the value as an object, which the member
/// converts to `TResult`. Its `CreateQuery` members throw
/// NotSupportedException, as its stubs name them.
#[psclass(name = "Hello.ConstantProvider", mode = proxy, implements = ["System.Linq.IQueryProvider"], stubs = ["CreateQuery"])]
#[derive(Clone, Default)]
pub struct ConstantProvider {
    /// The type arguments the last `Execute<TResult>` was called with, by
    /// name, separated by commas.
    pub last_types: String,
}

/// Methods backing a `Hello.ConstantProvider`'s members.
#[psmethods]
impl ConstantProvider {
    /// A provider that has executed nothing yet.
    pub fn new() -> PsResult<ConstantProvider> {
        Ok(ConstantProvider::default())
    }

    /// The value of `expression`, a constant expression, which
    /// `Execute<TResult>` converts to `TResult`.
    #[member = "Execute"]
    pub fn execute_as(&mut self, types: &[PsType], expression: PsObject) -> PsResult<PsObject> {
        self.last_types = types.iter().map(PsType::name).collect::<Vec<&str>>().join(",");
        expression.get("Value")
    }

    /// The value of `expression`, a constant expression.
    #[member = "Execute"]
    pub fn execute(&self, expression: PsObject) -> PsResult<PsObject> {
        expression.get("Value")
    }
}

/// A temperature, which converts from and to other types through its
/// PSTypeConverter: from text such as `21.5C` or `70F`, or a number of
/// degrees Celsius, and to a double, an int or text. It has no
/// constructor, so a script makes one by converting a value.
#[psclass(name = "Hello.Temperature", mode = proxy, converter = [from_any, to_any])]
#[derive(Clone)]
pub struct Temperature {
    /// Degrees Celsius.
    pub celsius: f64,
}

/// Methods behind a `Hello.Temperature`'s converter.
#[psmethods]
impl Temperature {
    /// The temperature `value` gives: text ending in `C` or `F`, or a
    /// number of degrees Celsius; None for any other value, which the
    /// converter reports as one it cannot convert.
    pub fn from_any(value: PsObject) -> PsResult<Option<Temperature>> {
        FROM_ANY_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let celsius = match value.type_name()?.as_str() {
            "System.String" => {
                let text = String::from_ps(&value)?;
                let text = text.trim();
                let (number, scale) = match text.char_indices().last() {
                    Some((at, scale)) => (&text[..at], scale),
                    None => return Ok(None),
                };
                let degrees = match degrees_in(number)? {
                    Some(degrees) => degrees,
                    None => return Ok(None),
                };
                match scale {
                    'C' | 'c' => degrees,
                    'F' | 'f' => (degrees - 32.0) * 5.0 / 9.0,
                    _other => return Ok(None),
                }
            }
            "System.Int32" | "System.Int64" | "System.Double" | "System.Single" | "System.Decimal" => f64::from_ps(&value)?,
            _other => return Ok(None),
        };
        Ok(Some(Temperature { celsius }))
    }

    /// The temperature as `to`: degrees Celsius as a double or a rounded
    /// int, or text such as `21.5C`; None for any other type.
    pub fn to_any(&self, to: PsType) -> PsResult<Option<PsObject>> {
        match to.name() {
            "System.Double" => Ok(Some(self.celsius.into_ps()?)),
            "System.Int32" => Ok(Some((self.celsius.round() as i32).into_ps()?)),
            "System.String" => Ok(Some(format!("{}C", self.celsius).into_ps()?)),
            _other => Ok(None),
        }
    }

    /// How many times `from_any` has run in this process: once for each
    /// conversion, since the converter stores the result `CanConvertFrom`
    /// got for the `ConvertFrom` that follows.
    pub fn from_any_calls() -> PsResult<i64> {
        i64::try_from(FROM_ANY_CALLS.load(std::sync::atomic::Ordering::Relaxed))
            .map_err(|e| PsError::new(ErrorCategory::LimitsExceeded, "HelloTemperatureCalls", format!("the count does not fit a long: {e}")))
    }
}

/// The calls `Temperature::from_any` has had.
static FROM_ANY_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The number of degrees `text` is, None for text that is not a number
/// written with digits, at most one point and an optional leading minus.
fn degrees_in(text: &str) -> PsResult<Option<f64>> {
    let text = text.trim();
    let numeric = !text.is_empty() && text.chars().enumerate().all(|(i, ch)| ch.is_ascii_digit() || ch == '.' || (i == 0 && ch == '-')) && text.matches('.').count() <= 1;
    if !numeric {
        return Ok(None);
    }
    match text.parse::<f64>() {
        Ok(degrees) => Ok(Some(degrees)),
        Err(e) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloTemperature", format!("{text:?} is not a number of degrees: {e}"))),
    }
}

/// Writes the double a `Hello.Fraction` is worth, for a fraction bound
/// from a value the class converts from, such as an integer.
///
/// # Examples
/// Get-RustFractionValue -Fraction 3
#[cmdlet(verb = "Get", noun = "RustFractionValue", output = ["System.Double"])]
#[derive(Default)]
pub struct GetRustFractionValue {
    /// The fraction, or a value the class converts from.
    #[param(mandatory, position = 0)]
    pub fraction: PsProxy<Fraction>,
}

impl Cmdlet for GetRustFractionValue {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.fraction.with(Fraction::to_double)??)
    }
}

/// Writes the degrees Celsius of a `Hello.Temperature`, for a temperature
/// bound from a value its converter converts, such as `70F`.
///
/// # Examples
/// Get-RustCelsius -Temperature 70F
#[cmdlet(verb = "Get", noun = "RustCelsius", output = ["System.Double"])]
#[derive(Default)]
pub struct GetRustCelsius {
    /// The temperature, or a value its converter converts.
    #[param(mandatory, position = 0)]
    pub temperature: PsProxy<Temperature>,
}

impl Cmdlet for GetRustCelsius {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.temperature.with(|t| t.celsius)?)
    }
}

/// A shape a script class derives from. `inheritable` unseals the class,
/// gives it a protected constructor whose Rust value is the Default, and
/// makes `Area` and `Describe` virtual, so a script class's override is
/// what .NET code calling a `Hello.Shape` reaches.
#[psclass(name = "Hello.Shape", mode = proxy, inheritable)]
#[derive(Clone)]
pub struct Shape {
    /// The shape's name.
    pub name: String,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { name: "shape".to_string() }
    }
}

/// Methods a derived script class overrides or calls.
#[psmethods]
impl Shape {
    /// The area: 0 for a plain shape, which a derived class overrides.
    pub fn area(&self) -> PsResult<f64> {
        Ok(0.0)
    }

    /// The name, and the area as a call on the object gives it, which is
    /// a derived class's override.
    pub fn describe(&self, this: &PsThis) -> PsResult<String> {
        let area = f64::from_ps(&this.object().call("Area", &[])?)?;
        Ok(format!("{}: {area}", self.name))
    }
}

/// Writes a `Hello.Shape`'s area, as a call on the object gives it, and
/// the name its Rust value has, for an object of a script class
/// deriving from it as for the class's own.
///
/// # Examples
/// Measure-RustShape -Shape $square
#[cmdlet(verb = "Measure", noun = "RustShape", output = ["System.String"])]
#[derive(Default)]
pub struct MeasureRustShape {
    /// The shape, of the class or of one deriving from it.
    #[param(mandatory, position = 0)]
    pub shape: PsProxy<Shape>,
}

impl Cmdlet for MeasureRustShape {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let area = f64::from_ps(&self.shape.object().call("Area", &[])?)?;
        let name = self.shape.with(|s| s.name.clone())?;
        ps.write(format!("{name} {area}"))
    }
}

/// An error a script throws and catches as a .NET exception, with a code
/// beside its message. `new` passes the message to `System.Exception`'s
/// constructor, and `base_args` does for one a cmdlet makes.
#[psclass(name = "Hello.Failure", mode = proxy, base = "System.Exception")]
#[derive(Clone)]
pub struct Failure {
    /// A number for the kind of failure, never below 0.
    pub code: i32,
    #[psfield(skip)]
    message: String,
}

/// Methods a script calls on a `Hello.Failure` object.
#[psmethods]
impl Failure {
    /// A failure with `message` and `code`, which is 0 or more.
    #[base(message)]
    pub fn new(message: String, code: i32) -> PsResult<Failure> {
        if code < 0 {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloCode", format!("a failure's code is 0 or more, not {code}")));
        }
        Ok(Failure { code, message })
    }

    /// The message, for the constructor of a failure Rust makes outside
    /// `new`.
    #[base]
    pub fn base_args(&self) -> PsResult<String> {
        Ok(self.message.clone())
    }
}

/// A `Hello.ByteStream` over the UTF-8 bytes of `-Text`, made by a cmdlet
/// rather than by `new`.
///
/// # Examples
/// [System.IO.StreamReader]::new((New-RustByteStream 'one')).ReadToEnd()
#[cmdlet(verb = "New", noun = "RustByteStream", output = ["Hello.ByteStream"])]
#[derive(Default)]
pub struct NewRustByteStream {
    /// The stream's text.
    #[param(mandatory, position = 0)]
    pub text: String,
}

impl Cmdlet for NewRustByteStream {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(ByteStream { bytes: self.text.clone().into_bytes(), at: 0 })
    }
}

/// A `Hello.Failure` made by a cmdlet, whose message reaches
/// `System.Exception`'s constructor through the class's `#[base]`
/// method.
///
/// # Examples
/// (New-RustFailure 'no route' 113).Message
#[cmdlet(verb = "New", noun = "RustFailure", output = ["Hello.Failure"])]
#[derive(Default)]
pub struct NewRustFailure {
    /// The failure's message.
    #[param(mandatory, position = 0)]
    pub message: String,
    /// Its code, 0 or more.
    #[param(mandatory, position = 1)]
    pub code: i32,
}

impl Cmdlet for NewRustFailure {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Failure::new(self.message.clone(), self.code)?)
    }
}

/// Sets every byte of `-Buffer`, the caller's own array, to `-Value`, in
/// place.
///
/// # Examples
/// $b = [byte[]]::new(4); Set-RustBytes $b 7; $b
#[cmdlet(verb = "Set", noun = "RustBytes")]
#[derive(Default)]
pub struct SetRustBytes {
    /// The array to set.
    #[param(mandatory, position = 0)]
    pub buffer: PsArrayMut<u8>,
    /// The value each byte takes.
    #[param(mandatory, position = 1)]
    pub value: u8,
}

impl Cmdlet for SetRustBytes {
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        let mut view = self.buffer.pin()?;
        view.fill(self.value);
        Ok(())
    }
}

/// A vector in the plane that PowerShell's own `+`, `-`, `*` and `/`
/// work on, through static methods, as a copied class declares its
/// operators.
#[psclass(name = "Hello.Vector", show = "({X}, {Y})", add = plus, sub = minus, mul = times, div = over)]
#[derive(Default, Clone)]
pub struct Vector {
    /// Across.
    pub x: f64,
    /// Up.
    pub y: f64,
}

/// Methods a script calls on `Hello.Vector`.
#[psmethods]
impl Vector {
    /// The vector (`x`, `y`).
    pub fn new(x: f64, y: f64) -> PsResult<Vector> {
        Ok(Vector { x, y })
    }

    /// `left + right`.
    pub fn plus(left: Vector, right: Vector) -> PsResult<Vector> {
        Ok(Vector { x: left.x + right.x, y: left.y + right.y })
    }

    /// `left - right`.
    pub fn minus(left: Vector, right: Vector) -> PsResult<Vector> {
        Ok(Vector { x: left.x - right.x, y: left.y - right.y })
    }

    /// `left * factor`.
    pub fn times(left: Vector, factor: f64) -> PsResult<Vector> {
        Ok(Vector { x: left.x * factor, y: left.y * factor })
    }

    /// `left / divisor`, refused for 0.
    pub fn over(left: Vector, divisor: f64) -> PsResult<Vector> {
        if divisor == 0.0 {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "VectorDivideByZero", "a vector cannot be divided by 0".to_string()));
        }
        Ok(Vector { x: left.x / divisor, y: left.y / divisor })
    }
}

/// A running total that PowerShell's own `+` and `%` work on, through
/// methods on the object, as a proxy class declares its operators.
#[psclass(name = "Hello.Tally", mode = proxy, add = add_to, rem = remainder)]
#[derive(Clone)]
pub struct Tally {
    /// The total.
    pub total: i64,
}

/// Methods a script calls on a `Hello.Tally` object.
#[psmethods]
impl Tally {
    /// A tally starting at `total`.
    pub fn new(total: i64) -> PsResult<Tally> {
        Ok(Tally { total })
    }

    /// A new tally `amount` more than this one, which stays as it was.
    pub fn add_to(&self, amount: i64) -> PsResult<Tally> {
        Ok(Tally { total: self.total + amount })
    }

    /// What is left of the total after dividing it by `divisor`, refused
    /// for 0.
    pub fn remainder(&self, divisor: i64) -> PsResult<i64> {
        self.total
            .checked_rem(divisor)
            .ok_or_else(|| PsError::new(ErrorCategory::InvalidArgument, "TallyDivideByZero", format!("{} has no remainder by {divisor}", self.total)))
    }
}

/// A timer whose waits are tasks, each finished on a thread of its own.
#[psclass(name = "Hello.Timer", mode = proxy)]
#[derive(Clone)]
pub struct Timer {
    /// How many waits it has started.
    pub started: i64,
}

/// Methods a script calls on a `Hello.Timer` object.
#[psmethods]
impl Timer {
    /// A timer that has started no wait.
    pub fn new() -> PsResult<Timer> {
        Ok(Timer { started: 0 })
    }

    /// Waits `ms` milliseconds on a thread of its own and returns `ms`,
    /// checking the cancellation token every 5 ms and ending canceled
    /// once the token is canceled. A negative `ms` faults the task.
    pub fn wait_async(&mut self, ms: i64, task: PsTask<i64>) -> PsResult<()> {
        self.started += 1;
        std::thread::spawn(move || {
            let span = match u64::try_from(ms) {
                Ok(span) => span,
                Err(e) => return task.fail(PsError::new(ErrorCategory::InvalidArgument, "HelloWait", format!("cannot wait {ms} ms: {e}"))),
            };
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(span);
            loop {
                if task.is_cancelled() {
                    return task.cancel();
                }
                let now = std::time::Instant::now();
                if now >= deadline {
                    return task.complete(ms);
                }
                std::thread::sleep((deadline - now).min(std::time::Duration::from_millis(5)));
            }
        });
        Ok(())
    }

    /// A task of no value, completed before it is returned.
    pub fn ping_async(&self, task: PsTask<()>) -> PsResult<()> {
        task.complete(());
        Ok(())
    }

    /// Drops its task without finishing it, which faults the task rather
    /// than leaving the caller waiting.
    pub fn forget_async(&self, task: PsTask<i64>) -> PsResult<()> {
        drop(task);
        Ok(())
    }

    /// The sum of `a` and `b`, returned from a thread of its own.
    pub fn sum_async(a: i64, b: i64, task: PsTask<i64>) -> PsResult<()> {
        std::thread::spawn(move || task.finish(a.checked_add(b).ok_or_else(|| PsError::new(ErrorCategory::InvalidArgument, "HelloSum", format!("{a} plus {b} overflows")))));
        Ok(())
    }

    /// How many waits it has started, or none before the first, returned
    /// from a thread of its own.
    pub fn started_async(&self, task: PsTask<Option<i64>>) -> PsResult<()> {
        let started = (self.started > 0).then_some(self.started);
        std::thread::spawn(move || task.complete(started));
        Ok(())
    }

    /// A copy of the timer once it has started a wait, or none before the
    /// first, returned from a thread of its own.
    pub fn copy_async(&self, task: PsTask<Option<Self>>) -> PsResult<()> {
        let copy = (self.started > 0).then(|| self.clone());
        std::thread::spawn(move || task.complete(copy));
        Ok(())
    }
}

/// What `Send-RustEvent` gives each event as its MessageData.
#[psclass(name = "Hello.EventData")]
#[derive(Default, Clone)]
pub struct EventData {
    /// The text the command was given.
    pub text: String,
    /// Which of the command's events this is, from 1.
    pub number: i64,
}

/// Raises the engine event `-SourceIdentifier` `-Count` times from a
/// worker thread the command starts, each with a `Hello.EventData` as its
/// MessageData: `-Text`, and which event it is, from 1. With `-Sender`
/// each event has that sender and, as its arguments, its number and
/// the count. With `-DelayMs` a thread the command leaves running raises
/// the events that long after the command returns.
///
/// # Examples
/// Send-RustEvent Hello.Tick -Text hi; Wait-Event -SourceIdentifier Hello.Tick -Timeout 5
/// Send-RustEvent Hello.Tick -Text later -DelayMs 500; Wait-Event -SourceIdentifier Hello.Tick -Timeout 5
#[cmdlet(verb = "Send", noun = "RustEvent")]
#[derive(Default)]
pub struct SendRustEvent {
    /// The source identifier the events are raised under.
    #[param(mandatory, position = 0)]
    pub source_identifier: String,
    /// The text in each event's MessageData.
    #[param]
    pub text: String,
    /// How many events to raise; one when absent.
    #[param(validate_range(1, 100000))]
    pub count: Option<i64>,
    /// The sender of each event, with its number and the count as its
    /// arguments.
    #[param]
    pub sender: Option<String>,
    /// How many milliseconds after the command returns a thread it leaves
    /// running raises the events.
    #[param(validate_range(0, 60000))]
    pub delay_ms: Option<i64>,
}

/// Raises `count` events under `id` through `events`, numbered from 1.
fn raise_numbered(events: &PsEvents, id: &str, text: &str, count: i64, sender: Option<&str>) -> PsResult<()> {
    for number in 1..=count {
        let data = EventData { text: text.to_string(), number };
        match sender {
            Some(sender) => events.raise_with(id, sender, vec![number, count], data)?,
            None => events.raise(id, data)?,
        }
    }
    Ok(())
}

impl Cmdlet for SendRustEvent {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let events = ps.events()?;
        let id = self.source_identifier.clone();
        let text = self.text.clone();
        let count = self.count.unwrap_or(1);
        let sender = self.sender.clone();
        match self.delay_ms {
            Some(ms) => {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(ms.unsigned_abs()));
                    if let Err(e) = raise_numbered(&events, &id, &text, count, sender.as_deref()) {
                        eprintln!("hello: Send-RustEvent could not raise {id} {ms} ms after it returned: {}", e.message);
                    }
                });
                Ok(())
            }
            None => ps.stream_from_worker(move |w: Worker<i64>| {
                if let Err(e) = raise_numbered(&events, &id, &text, count, sender.as_deref()) {
                    w.write_error(e);
                }
            }),
        }
    }
}

/// What each `Ticked` event of a `Hello.Draft` passes as its `e`.
#[psclass(name = "Hello.TickArgs")]
#[derive(Default, Clone)]
pub struct TickArgs {
    /// Which tick this is, from 1.
    pub number: i64,
}

/// A draft a binding can watch. It implements `INotifyPropertyChanged`
/// and `ICommand`, whose events PWRS declares for it, and declares
/// `Saved` and `Ticked` of its own. `SetText` raises `PropertyChanged`
/// for `Text`, and `CanExecuteChanged` when the text becomes empty or
/// stops being empty; `Execute` saves it and raises `Saved`; `Tick`
/// raises `Ticked` from a thread of its own.
#[psclass(
    name = "Hello.Draft",
    mode = proxy,
    implements = ["System.ComponentModel.INotifyPropertyChanged", "System.Windows.Input.ICommand"],
    events = ["Saved", "Ticked: System.EventHandler<Hello.TickArgs>"]
)]
#[derive(Clone, Default)]
pub struct Draft {
    /// The text, which `SetText` changes.
    pub text: String,
    /// How many times `Execute` has saved the draft.
    pub saves: i64,
}

/// Methods a script calls on a `Hello.Draft` object.
#[psmethods]
impl Draft {
    /// An empty draft.
    pub fn new() -> PsResult<Draft> {
        Ok(Draft::default())
    }

    /// Changes the text. `PropertyChanged` for `Text`, and
    /// `CanExecuteChanged` when the text became empty or stopped being
    /// empty, reach their handlers once this call returns, so a handler
    /// reading `Text` reads the new text.
    pub fn set_text(&mut self, this: &PsThis, text: String) -> PsResult<()> {
        let was_empty = self.text.is_empty();
        self.text = text;
        let changed = PsType::from_name("System.ComponentModel.PropertyChangedEventArgs").new(&["Text".into_ps()?])?;
        this.raise("PropertyChanged", changed)?;
        if was_empty != self.text.is_empty() {
            this.raise("CanExecuteChanged", ())?;
        }
        Ok(())
    }

    /// Whether `Execute` can save: while there is text, or `parameter`
    /// gives some.
    #[member = "CanExecute"]
    pub fn can_execute(&self, parameter: PsObject) -> PsResult<bool> {
        Ok(!self.text.is_empty() || !parameter.is_null())
    }

    /// Saves the draft, with `parameter`'s text when it gives one: counts
    /// the save and raises `Saved`.
    #[member = "Execute"]
    pub fn execute(&mut self, this: &PsThis, parameter: PsObject) -> PsResult<()> {
        if !parameter.is_null() {
            self.text = String::from_ps(&parameter)?;
        }
        self.saves += 1;
        this.raise("Saved", ())
    }

    /// Raises `Ticked` `count` times, numbered from 1, from a thread this
    /// starts and leaves running, and the object stays alive while it raises.
    /// A handler `Register-ObjectEvent` added receives each one; a script
    /// block added with `add_Ticked` fails there, as it fails on any thread
    /// a runspace does not run on.
    pub fn tick(&self, this: &PsThis, count: i64) -> PsResult<()> {
        let this = this.clone();
        std::thread::spawn(move || {
            for number in 1..=count {
                if let Err(e) = this.raise("Ticked", TickArgs { number }) {
                    eprintln!("hello: raising Ticked {number} of {count} failed: {}", e.message);
                    return;
                }
            }
        });
        Ok(())
    }
}

/// Watches a folder through a Rust callback subscribed to a
/// `FileSystemWatcher`'s `Created` event, which .NET raises on threads of
/// its own, makes `-Create` files in the folder, and writes the name of
/// each file the callback received an event for and whether the callback ran on
/// a thread other than the pipeline's, sorted by name. Waits until the
/// callback has received an event for every file or the pipeline stops,
/// for at most 60 seconds; past that it fails.
///
/// # Examples
/// Watch-RustFolder -Path $env:TEMP\watched -Create 3
#[cmdlet(verb = "Watch", noun = "RustFolder", output = ["System.String"])]
#[derive(Default)]
pub struct WatchRustFolder {
    /// The folder to watch, which must exist.
    #[param(mandatory, position = 0)]
    pub path: std::path::PathBuf,
    /// How many files to make; three when absent.
    #[param(validate_range(1, 1000))]
    pub create: Option<i64>,
}

impl Cmdlet for WatchRustFolder {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let count = self.create.unwrap_or(3);
        let watcher = PsType::from_name("System.IO.FileSystemWatcher").new(&[self.path.display().to_string().into_ps()?])?;
        let (heard, names) = std::sync::mpsc::channel::<(String, std::thread::ThreadId)>();
        let created = watcher.subscribe("Created", move |_sender, args| {
            let name = String::from_ps(&args[0].get("Name")?)?;
            match heard.send((name, std::thread::current().id())) {
                Ok(()) => Ok(()),
                // The command has stopped listening: the file is not counted.
                Err(std::sync::mpsc::SendError(_)) => Ok(()),
            }
        })?;
        watcher.set("EnableRaisingEvents", &true.into_ps()?)?;
        for i in 1..=count {
            std::fs::write(self.path.join(format!("watched-{i}.txt")), b"watched")?;
        }
        let pipeline = std::thread::current().id();
        let mut seen: Vec<(String, bool)> = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while (seen.len() as i64) < count && !ps.stopping() {
            if std::time::Instant::now() >= deadline {
                created.unsubscribe()?;
                watcher.call("Dispose", &[])?;
                return Err(PsError::new(
                    ErrorCategory::OperationTimeout,
                    "WatchTimedOut",
                    format!("waited 60 seconds for the Created events of {count} files and saw {}", seen.len()),
                ));
            }
            match names.recv_timeout(std::time::Duration::from_millis(50)) {
                // macOS reports one file's creation more than once at times,
                // so each file counts once.
                Ok((name, thread)) => {
                    if !seen.iter().any(|(known, _)| *known == name) {
                        seen.push((name, thread != pipeline));
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        created.unsubscribe()?;
        watcher.call("Dispose", &[])?;
        seen.sort();
        for (name, off_pipeline) in seen {
            ps.write(format!("{name} {off_pipeline}"))?;
        }
        Ok(())
    }
}

/// Watches a folder through the runspace's event queue, as
/// `Register-ObjectEvent` does, makes `-Create` files in it, and writes
/// the name of each file whose `Created` event it read back from the
/// queue, sorted by name. Waits until it has read one for every file or
/// the pipeline stops, for at most 60 seconds; past that it fails.
///
/// # Examples
/// Watch-RustFolderQueue -Path $env:TEMP\watched -Create 3
#[cmdlet(verb = "Watch", noun = "RustFolderQueue", output = ["System.String"])]
#[derive(Default)]
pub struct WatchRustFolderQueue {
    /// The folder to watch, which must exist.
    #[param(mandatory, position = 0)]
    pub path: std::path::PathBuf,
    /// How many files to make; three when absent.
    #[param(validate_range(1, 1000))]
    pub create: Option<i64>,
    /// The source identifier the events are queued under.
    #[param]
    pub source_identifier: Option<String>,
}

impl Cmdlet for WatchRustFolderQueue {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let count = self.create.unwrap_or(3);
        let id = self.source_identifier.clone().unwrap_or_else(|| "Hello.WatchedFolder".to_string());
        let watcher = PsType::from_name("System.IO.FileSystemWatcher").new(&[self.path.display().to_string().into_ps()?])?;
        let events = ps.events()?;
        let subscription = events.subscribe(&watcher, "Created", &id)?;
        watcher.set("EnableRaisingEvents", &true.into_ps()?)?;
        for i in 1..=count {
            std::fs::write(self.path.join(format!("queued-{i}.txt")), b"queued")?;
        }
        let mut names: Vec<String> = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while (names.len() as i64) < count {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err(PsError::new(
                    ErrorCategory::OperationTimeout,
                    "WatchTimedOut",
                    format!("waited 60 seconds for the Created events of {count} files and saw {}", names.len()),
                ));
            }
            match events.wait(&id, Some(left))? {
                // macOS reports one file's creation more than once at times,
                // so each file counts once.
                Some(record) => {
                    let name = String::from_ps(&record.source_event_args.get("Name")?)?;
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                None if ps.stopping() => break,
                None => {}
            }
        }
        subscription.unsubscribe()?;
        watcher.call("Dispose", &[])?;
        names.sort();
        for name in names {
            ps.write(name)?;
        }
        Ok(())
    }
}

/// A COM object made as a script makes one, with `New-Object -ComObject`,
/// run through the cmdlet's pipeline.
fn new_com_object(ps: &Pipeline<'_>, prog_id: &str) -> PsResult<PsObject> {
    let made = ps.invoke("New-Object", &[("ComObject", prog_id.into_ps()?)])?;
    made.into_iter()
        .next()
        .ok_or_else(|| PsError::new(ErrorCategory::ObjectNotFound, "HelloNoComObject", format!("New-Object -ComObject {prog_id} wrote nothing")))
}

/// Fills a `Scripting.Dictionary` from Rust through its COM interface:
/// the one `-Dictionary` passes in, or one made with
/// `New-Object -ComObject`. An empty one first has its `CompareMode` set
/// to text, so keys match without regard to case. Adds each `-Key` with
/// the `-Value` at its position, then writes what Rust reads back: the
/// `Count`, whether `-Find` `Exists`, the `Item` under `-Find`, and the
/// keys, enumerated, in order.
///
/// # Examples
/// Test-RustComDictionary -Key a, b -Value 1, 2 -Find A
#[cmdlet(verb = "Test", noun = "RustComDictionary", output = ["System.String"])]
#[derive(Default)]
pub struct TestRustComDictionary {
    /// A `Scripting.Dictionary` to fill; one is made when absent.
    #[param]
    pub dictionary: Option<PsObject>,
    /// The keys to add.
    #[param(mandatory)]
    pub key: Vec<String>,
    /// The value for each key, by position.
    #[param(mandatory)]
    pub value: Vec<String>,
    /// The key to look up once they are added.
    #[param(mandatory)]
    pub find: String,
}

impl Cmdlet for TestRustComDictionary {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.key.len() != self.value.len() {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloKeysAndValues", format!("{} keys and {} values were given", self.key.len(), self.value.len())));
        }
        let dictionary = match &self.dictionary {
            Some(given) => given.clone(),
            None => new_com_object(ps, "Scripting.Dictionary")?,
        };
        if i32::from_ps(&dictionary.get("Count")?)? == 0 {
            // CompareMode changes only while the dictionary is empty; 1 is TextCompare.
            dictionary.set("CompareMode", &1i32.into_ps()?)?;
        }
        for (key, value) in self.key.iter().zip(&self.value) {
            dictionary.call("Add", &[key.as_str().into_ps()?, value.as_str().into_ps()?])?;
        }
        let find = self.find.as_str().into_ps()?;
        ps.write(format!("Count={}", i32::from_ps(&dictionary.get("Count")?)?))?;
        ps.write(format!("Exists={}", bool::from_ps(&dictionary.call("Exists", std::slice::from_ref(&find))?)?))?;
        ps.write(format!("Item={}", String::from_ps(&dictionary.call("Item", &[find])?)?))?;
        ps.write(format!("Keys={}", <Vec<String>>::from_ps(&dictionary)?.join(",")))?;
        Ok(())
    }
}

/// Enumerates `-Collection`, a COM collection passed in, such as a
/// `Scripting.Dictionary`, whose items are its keys, or a
/// `FileSystemObject`'s `Drives`, and writes each item, or with
/// `-Property` that property of each, read through the item's own COM
/// interface.
///
/// # Examples
/// Get-RustComItem -Collection (New-Object -ComObject Scripting.FileSystemObject).Drives -Property DriveLetter
#[cmdlet(verb = "Get", noun = "RustComItem", output = ["System.Object"])]
#[derive(Default)]
pub struct GetRustComItem {
    /// The COM collection to enumerate.
    #[param(mandatory, position = 0)]
    pub collection: PsObject,
    /// The property of each item to write; the item itself when absent.
    #[param]
    pub property: Option<String>,
}

impl Cmdlet for GetRustComItem {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        for item in <Vec<PsObject>>::from_ps(&self.collection)? {
            match &self.property {
                Some(name) => ps.write(item.get(name)?)?,
                None => ps.write(item)?,
            }
        }
        Ok(())
    }
}

/// Makes a COM object with `New-Object -ComObject` through the pipeline,
/// drops every handle Rust had to it, and writes a `WeakReference` to the
/// object, which is dead once the collector has run, since PWRS has no
/// reference left to the object.
///
/// # Examples
/// New-RustComWeakReference -ProgId Scripting.Dictionary
#[cmdlet(verb = "New", noun = "RustComWeakReference", output = ["System.WeakReference"])]
#[derive(Default)]
pub struct NewRustComWeakReference {
    /// The ProgID of the COM class to make.
    #[param(mandatory, position = 0)]
    pub prog_id: String,
}

impl Cmdlet for NewRustComWeakReference {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let made = new_com_object(ps, &self.prog_id)?;
        let weak = PsType::from_name("System.WeakReference").new(&[made.get("psobject")?.get("BaseObject")?])?;
        drop(made);
        ps.write(weak)
    }
}

/// What an `SWbemSink`'s events tell the callbacks of `Invoke-RustWmiQuery`.
enum WmiHeard {
    /// `OnObjectReady`: the property's value of one object found.
    Ready(String),
    /// `OnCompleted`: the query's result, 0 when it succeeded.
    Completed(i32),
}

/// The value of `property` of a WMI scripting object, read through its
/// `Properties_` collection, as text; empty for a null.
fn wmi_property(object: &PsObject, property: &str) -> PsResult<String> {
    let value = object.get("Properties_")?.call("Item", &[property.into_ps()?])?.get("Value")?;
    if value.is_null() { Ok(String::new()) } else { String::from_ps(&value) }
}

/// Runs a WQL query asynchronously through WMI's scripting objects, each
/// made with `New-Object -ComObject`: an `SWbemSink` raises
/// `OnObjectReady` for each object the query finds and then
/// `OnCompleted`, events of a COM object made late-bound, which
/// `Register-ObjectEvent` cannot reach. Writes `-Property` of each object
/// found, in the order WMI delivered them. Without `-Queue` a Rust
/// callback takes each event, while the pipeline thread waits on a
/// `WaitHandle`, a wait that delivers the events of a COM object made on
/// the thread; with `-Queue` they go through the runspace's event queue
/// and are read back with `PsEvents::wait`.
///
/// # Examples
/// Invoke-RustWmiQuery -Query 'select Caption from Win32_OperatingSystem' -Property Caption
#[cmdlet(verb = "Invoke", noun = "RustWmiQuery", output = ["System.String"])]
#[derive(Default)]
pub struct InvokeRustWmiQuery {
    /// The WQL query.
    #[param(mandatory, position = 0)]
    pub query: String,
    /// The property of each object found to write.
    #[param(mandatory)]
    pub property: String,
    /// Read the events back from the runspace's event queue.
    #[param]
    pub queue: bool,
    /// How long to wait for `OnCompleted`, in seconds, at most 60; 30 when
    /// absent.
    #[param(validate_range(1, 60))]
    pub timeout_seconds: Option<i64>,
}

impl Cmdlet for InvokeRustWmiQuery {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let seconds = self.timeout_seconds.unwrap_or(30);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds.unsigned_abs());
        let sink = new_com_object(ps, "WbemScripting.SWbemSink")?;
        let services = new_com_object(ps, "WbemScripting.SWbemLocator")?.call("ConnectServer", &[".".into_ps()?, "root\\cimv2".into_ps()?])?;
        let (found, completed) = if self.queue { self.through_queue(ps, &sink, &services, deadline)? } else { self.through_callbacks(ps, &sink, &services, deadline)? };
        match completed {
            Some(0) => {}
            Some(code) => return Err(PsError::new(ErrorCategory::InvalidResult, "HelloWmiFailed", format!("the query completed with HRESULT 0x{code:08X}"))),
            None if ps.stopping() => return Ok(()),
            None => return Err(PsError::new(ErrorCategory::OperationTimeout, "HelloWmiTimeout", format!("the SWbemSink raised no OnCompleted within {seconds} s"))),
        }
        for value in found {
            ps.write(value)?;
        }
        Ok(())
    }
}

impl InvokeRustWmiQuery {
    /// Takes the sink's events in Rust callbacks, waiting on a
    /// `ManualResetEvent` in 50 ms slices until `OnCompleted`.
    fn through_callbacks(&self, ps: &Pipeline<'_>, sink: &PsObject, services: &PsObject, deadline: std::time::Instant) -> PsResult<(Vec<String>, Option<i32>)> {
        let (heard, events) = std::sync::mpsc::channel::<WmiHeard>();
        let ready_heard = heard.clone();
        let property = self.property.clone();
        let ready = sink.subscribe("OnObjectReady", move |_sender, args| {
            let value = wmi_property(&args[0], &property)?;
            match ready_heard.send(WmiHeard::Ready(value)) {
                Ok(()) => Ok(()),
                // The command has stopped listening: the object is not written.
                Err(std::sync::mpsc::SendError(_)) => Ok(()),
            }
        })?;
        let done = sink.subscribe("OnCompleted", move |_sender, args| {
            match heard.send(WmiHeard::Completed(i32::from_ps(&args[0])?)) {
                Ok(()) => Ok(()),
                // The command has stopped listening: nothing waits for the end.
                Err(std::sync::mpsc::SendError(_)) => Ok(()),
            }
        })?;
        services.call("ExecQueryAsync", &[sink.clone(), self.query.as_str().into_ps()?])?;
        let wake = PsType::from_name("System.Threading.ManualResetEvent").new(&[false.into_ps()?])?;
        let mut found = Vec::new();
        let mut completed = None;
        while completed.is_none() {
            match events.try_recv() {
                Ok(WmiHeard::Ready(value)) => found.push(value),
                Ok(WmiHeard::Completed(code)) => completed = Some(code),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if ps.stopping() || std::time::Instant::now() >= deadline {
                        break;
                    }
                    wake.call("WaitOne", &[50i32.into_ps()?])?;
                }
            }
        }
        ready.unsubscribe()?;
        done.unsubscribe()?;
        wake.call("Dispose", &[])?;
        Ok((found, completed))
    }

    /// Queues the sink's events in the runspace's event queue and reads
    /// them back, waiting with `PsEvents::wait` in 50 ms slices until
    /// `OnCompleted`.
    fn through_queue(&self, ps: &Pipeline<'_>, sink: &PsObject, services: &PsObject, deadline: std::time::Instant) -> PsResult<(Vec<String>, Option<i32>)> {
        let events = ps.events()?;
        let ready = events.subscribe(sink, "OnObjectReady", "Hello.WmiReady")?;
        let done = events.subscribe(sink, "OnCompleted", "Hello.WmiCompleted")?;
        services.call("ExecQueryAsync", &[sink.clone(), self.query.as_str().into_ps()?])?;
        let mut completed = None;
        while completed.is_none() && !ps.stopping() && std::time::Instant::now() < deadline {
            if let Some(record) = events.wait("Hello.WmiCompleted", Some(std::time::Duration::from_millis(50)))? {
                completed = Some(i32::from_ps(&record.source_args[0])?);
            }
        }
        let mut found = Vec::new();
        for record in events.take("Hello.WmiReady")? {
            found.push(wmi_property(&record.source_args[0], &self.property)?);
        }
        ready.unsubscribe()?;
        done.unsubscribe()?;
        Ok((found, completed))
    }
}

/// How many times each event a `Register-RustComEvent` handler is on has
/// been raised, by event name.
static COM_EVENT_COUNTS: std::sync::Mutex<std::collections::BTreeMap<String, i64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Subscribes a handler that counts its raises to the event `-EventName`
/// of the COM object `-InputObject`, and leaves it attached until the
/// runtime detaches it: when the runspace that ran this closes or the
/// module unloads, the runtime detaches every handler a module still has
/// on a COM object. `Get-RustComEventCount` reads the counts.
///
/// # Examples
/// Register-RustComEvent -InputObject (New-Object -ComObject WbemScripting.SWbemSink) -EventName OnCompleted
#[cmdlet(verb = "Register", noun = "RustComEvent")]
#[derive(Default)]
pub struct RegisterRustComEvent {
    /// The COM object whose event to count.
    #[param(mandatory, position = 0)]
    pub input_object: PsObject,
    /// The event to count.
    #[param(mandatory, position = 1)]
    pub event_name: String,
}

impl Cmdlet for RegisterRustComEvent {
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        let name = self.event_name.clone();
        let handler = self.input_object.subscribe(&self.event_name, move |_sender, _args| {
            *COM_EVENT_COUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(name.clone()).or_insert(0) += 1;
            Ok(())
        })?;
        // Left attached on purpose: the runtime's detach at the runspace's close or
        // the module's unload is what removes it.
        std::mem::forget(handler);
        Ok(())
    }
}

/// How many times the event `-EventName` has been raised to a
/// `Register-RustComEvent` handler: 0 for an event no such handler has received.
///
/// # Examples
/// Get-RustComEventCount -EventName OnCompleted
#[cmdlet(verb = "Get", noun = "RustComEventCount", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustComEventCount {
    /// The event whose raises to count.
    #[param(mandatory, position = 0)]
    pub event_name: String,
}

impl Cmdlet for GetRustComEventCount {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let counts = COM_EVENT_COUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = match counts.get(&self.event_name) {
            Some(n) => *n,
            None => 0,
        };
        drop(counts);
        ps.write(count)
    }
}

/// Subscribes the runspace's event queue to a `Hello.Draft`'s `Ticked`
/// event, has the draft tick `-Count` times from its own thread, and
/// writes each tick's number in the order the queue gives the records
/// back, which is the order the thread raised them in. It waits for the
/// ticks for at most 60 seconds; past that it fails.
///
/// # Examples
/// Receive-RustTicks -Draft ([Hello.Draft]::new()) -Count 5
#[cmdlet(verb = "Receive", noun = "RustTicks", output = ["System.Int64"])]
#[derive(Default)]
pub struct ReceiveRustTicks {
    /// The draft whose ticks are read.
    #[param(mandatory, position = 0)]
    pub draft: PsProxy<Draft>,
    /// How many ticks to read; ten when absent.
    #[param(validate_range(1, 100000))]
    pub count: Option<i64>,
}

impl Cmdlet for ReceiveRustTicks {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let count = self.count.unwrap_or(10);
        let id = "Hello.Ticks";
        let events = ps.events()?;
        let subscription = events.subscribe(self.draft.object(), "Ticked", id)?;
        self.draft.object().call("Tick", &[count.into_ps()?])?;
        // Everything waiting is taken at once; the phase waits only when
        // nothing is queued.
        let mut read = 0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while read < count {
            let mut records = events.take(id)?;
            if records.is_empty() {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    return Err(PsError::new(
                        ErrorCategory::OperationTimeout,
                        "TicksTimedOut",
                        format!("waited 60 seconds for {count} Ticked events and read {read}"),
                    ));
                }
                match events.wait(id, Some(left))? {
                    Some(record) => records.push(record),
                    None if ps.stopping() => break,
                    None => {}
                }
            }
            for record in records {
                let tick = match record.source_args.get(1) {
                    Some(tick) => tick,
                    None => return Err(PsError::new(ErrorCategory::InvalidData, "HelloNoTick", "a Ticked record has no TickArgs after its sender")),
                };
                ps.write(i64::from_ps(&tick.get("Number")?)?)?;
                read += 1;
            }
        }
        subscription.unsubscribe()
    }
}

/// The COM apartment a worker thread was in before it called
/// `pwrs::thread::enter_sta`, while the guard was alive, and after.
#[psclass(name = "Hello.Apartments")]
#[derive(Default, Clone)]
pub struct Apartments {
    /// Before the thread entered one.
    pub before: String,
    /// While the guard was alive.
    pub inside: String,
    /// After the guard dropped.
    pub after: String,
}

/// The calling thread's apartment by name, `NoCom` where there is no COM.
fn apartment_name() -> String {
    match pwrs::thread::apartment() {
        Some(apartment) => format!("{apartment:?}"),
        None => "NoCom".to_string(),
    }
}

/// Reports the COM apartment a worker thread the command starts is in
/// before it calls `pwrs::thread::enter_sta`, while the guard that call
/// returns is alive, and after: on Windows `Sta` while the guard lives, and
/// elsewhere `NoCom` throughout, since there the guard does nothing.
///
/// # Examples
/// Get-RustApartment
#[cmdlet(verb = "Get", noun = "RustApartment", output = ["Hello.Apartments"])]
#[derive(Default)]
pub struct GetRustApartment;

impl Cmdlet for GetRustApartment {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.stream_from_worker(|w: Worker<Apartments>| {
            let before = apartment_name();
            let inside = match pwrs::thread::enter_sta() {
                Ok(_sta) => apartment_name(),
                Err(e) => {
                    w.write_error(e);
                    return;
                }
            };
            let after = apartment_name();
            w.write(Apartments { before, inside, after });
        })
    }
}

/// Writes one value of each CLR width, in the order sbyte, short,
/// int, byte, ushort, uint, float, long, double, so a caller can read
/// back the type the engine gave each one.
///
/// # Examples
/// Get-RustWidths | ForEach-Object { $_.GetType().Name }
#[cmdlet(verb = "Get", noun = "RustWidths")]
#[derive(Default)]
pub struct GetRustWidths;

impl Cmdlet for GetRustWidths {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(1i8)?;
        ps.write(2i16)?;
        ps.write(3i32)?;
        ps.write(4u8)?;
        ps.write(5u16)?;
        ps.write(6u32)?;
        ps.write(7.5f32)?;
        ps.write(8i64)?;
        ps.write(9.5f64)
    }
}

/// The tag PWRS gives one object's type, as a number, and
/// `PS_TYPE_OBJECT` (0) for a type outside the vocabulary.
///
/// # Examples
/// `Get-RustTypeTag -InputObject ([int]1)`
#[cmdlet(verb = "Get", noun = "RustTypeTag", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustTypeTag {
    /// The object whose type to name.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub input_object: PsObject,
}

impl Cmdlet for GetRustTypeTag {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(i64::from(self.input_object.type_tag()?))
    }
}

/// Reads a decimal into its four `Decimal.GetBits` words and builds a
/// new one from them, so a round trip through Rust is observable.
///
/// # Examples
/// Get-RustDecimalRoundTrip -Value 123.456
#[cmdlet(verb = "Get", noun = "RustDecimalRoundTrip", output = ["System.Decimal"])]
#[derive(Default)]
pub struct GetRustDecimalRoundTrip {
    /// The value to take apart and rebuild.
    #[param(mandatory, position = 0)]
    pub value: PsObject,
    /// Write the scale instead of the value.
    #[param]
    pub scale: bool,
}

impl Cmdlet for GetRustDecimalRoundTrip {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let d = PsDecimal::from_ps(&self.value)?;
        if self.scale {
            return ps.write(i64::from(d.scale()));
        }
        ps.write(d)
    }
}

/// Sums a `Decimal[]` by pinning it, which reads the whole array as
/// one block rather than one object at a time.
///
/// # Examples
/// Measure-RustDecimalBlock -Value ([decimal[]](1.5, 2.25))
#[cmdlet(verb = "Measure", noun = "RustDecimalBlock", output = ["System.Decimal"])]
#[derive(Default)]
pub struct MeasureRustDecimalBlock {
    /// The array to pin.
    #[param(mandatory, position = 0)]
    pub value: PsObject,
}

impl Cmdlet for MeasureRustDecimalBlock {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        // Every element must share one scale for the words to add,
        // which is why this refuses a mixed block rather than returning
        // a wrong total.
        let block = self.value.pin::<PsDecimalBits>()?.to_vec();
        let mut total: i64 = 0;
        let mut scale = None;
        for bits in &block {
            let d = PsDecimal::from(*bits);
            if d.hi != 0 || d.mid != 0 {
                return Err(PsError::new(
                    ErrorCategory::InvalidArgument,
                    "HelloDecimalTooWide",
                    "this sums only values whose mantissa fits the low word",
                ));
            }
            match scale {
                None => scale = Some(d.scale()),
                Some(s) if s == d.scale() => {}
                Some(s) => {
                    return Err(PsError::new(
                        ErrorCategory::InvalidArgument,
                        "HelloDecimalScale",
                        format!("scale {} does not match {s}", d.scale()),
                    ))
                }
            }
            let magnitude = i64::from(d.lo);
            total += if d.is_negative() { -magnitude } else { magnitude };
        }
        let flags = i32::from(scale.unwrap_or(0)) << 16;
        let negative = total < 0;
        let magnitude = total.unsigned_abs();
        ps.write(PsDecimal::from_bits(
            magnitude as i32,
            (magnitude >> 32) as i32,
            0,
            if negative { flags | i32::MIN } else { flags },
        ))
    }
}

/// Round-trips a `DateTimeOffset`, or writes its offset in minutes.
///
/// # Examples
/// `Get-RustOffset -Value ([datetimeoffset]::Now) -Minutes`
#[cmdlet(verb = "Get", noun = "RustOffset")]
#[derive(Default)]
pub struct GetRustOffset {
    /// The value to read.
    #[param(mandatory, position = 0)]
    pub value: PsObject,
    /// Write the offset in whole minutes instead of the value.
    #[param]
    pub minutes: bool,
    /// Write the same instant as ticks on the UTC clock.
    #[param]
    pub utc_ticks: bool,
}

impl Cmdlet for GetRustOffset {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let v = PsDateTimeOffset::from_ps(&self.value)?;
        if self.minutes {
            return ps.write(i64::from(v.offset_minutes));
        }
        if self.utc_ticks {
            return ps.write(v.to_utc_ticks());
        }
        ps.write(v)
    }
}

/// Runs another command by name from Rust and writes what it wrote:
/// `Get-Greeting` from this module unless `-Command` names another,
/// with `-Name` bound as its `Name` parameter when given; or, with
/// `-Sort`, `Sort-Object` over those numbers piped in. No script block
/// is built for any of it.
///
/// # Examples
/// Get-RustComposed -Name Ada
/// Get-RustComposed -Command Get-Location
/// Get-RustComposed -Sort 3, 1, 2
#[cmdlet(verb = "Get", noun = "RustComposed")]
#[derive(Default)]
pub struct GetRustComposed {
    /// The command to run; `Get-Greeting` when absent.
    #[param]
    pub command: Option<String>,
    /// Bound as the command's `Name` parameter when given.
    #[param(position = 0)]
    pub name: Option<String>,
    /// Numbers piped into `Sort-Object` instead of running a command.
    #[param]
    pub sort: Option<Vec<i64>>,
}

impl Cmdlet for GetRustComposed {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let results = if let Some(numbers) = &self.sort {
            ps.invoke_with_input("Sort-Object", &[], Some(&numbers.clone().into_ps()?))?
        } else {
            let command = self.command.as_deref().unwrap_or("Get-Greeting");
            let mut parameters: Vec<(&str, PsObject)> = Vec::new();
            if let Some(name) = &self.name {
                parameters.push(("Name", name.clone().into_ps()?));
            }
            ps.invoke(command, &parameters)?
        };
        for result in &results {
            ps.write_object(result)?;
        }
        Ok(())
    }
}

/// Reads from the person at the console through the host's own prompts
/// and writes what they entered: `Line` reads a line, `Secure` reads one
/// without echo and writes only its length, `Choice` offers
/// `-Choices` and writes the index chosen. A host that cannot prompt
/// raises the engine's own error.
///
/// # Examples
/// Read-RustHost Line
/// Read-RustHost Choice -Choices '&Yes', '&No'
#[cmdlet(verb = "Read", noun = "RustHost")]
#[derive(Default)]
pub struct ReadRustHost {
    /// `Line`, `Secure` or `Choice`.
    #[param(mandatory, position = 0)]
    pub kind: String,
    /// The labels offered for `Choice`; `&` marks the hot key.
    #[param]
    pub choices: Option<Vec<String>>,
    /// Written to the host's own output before prompting, off the
    /// pipeline.
    #[param]
    pub say: Option<String>,
}

impl Cmdlet for ReadRustHost {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let ui = ps.host_ui()?;
        if let Some(text) = &self.say {
            ui.write_line(text)?;
        }
        match self.kind.as_str() {
            "Line" => ps.write(ui.read_line()?),
            "Secure" => ps.write(ui.read_line_as_secure_string()?.len()? as i64),
            "Choice" => {
                let labels = self.choices.clone().unwrap_or_default();
                let choices: Vec<(&str, &str)> = labels.iter().map(|l| (l.as_str(), "")).collect();
                ps.write(ui.prompt_for_choice("Choose", "Which one?", &choices, 0)? as i64)
            }
            other => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloReadKind", format!("{other} is not Line, Secure or Choice"))),
        }
    }
}

/// Writes where it stands in its pipeline, as `position/length`, and
/// passes anything piped into it straight through, so a chain of them
/// shows every position in it. The place is read in `begin`, which is
/// where a command that needs its position before any input arrives
/// reads it, and written at `end`.
///
/// # Examples
/// Get-RustInvocation
/// Get-RustInvocation | Get-RustInvocation | Get-RustInvocation
#[cmdlet(verb = "Get", noun = "RustInvocation", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustInvocation {
    /// Passed through untouched.
    #[param(value_from_pipeline)]
    pub input_object: Option<PsObject>,
    place: String,
}

impl Cmdlet for GetRustInvocation {
    fn begin(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let invocation = ps.invocation()?;
        let position = i64::from_ps(&invocation.get("PipelinePosition")?)?;
        let length = i64::from_ps(&invocation.get("PipelineLength")?)?;
        self.place = format!("{position}/{length}");
        Ok(())
    }

    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if let Some(input) = &self.input_object {
            ps.write_object(input)?;
        }
        Ok(())
    }

    fn end(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.place.clone())
    }
}

/// Reads an `ErrorRecord`'s parts from Rust and writes them as
/// `category|id|message|target`, with `target` the target object's
/// text, or empty when the record has none.
///
/// # Examples
/// try { Get-Item nope -ErrorAction Stop } catch { $_ | Get-RustErrorInfo }
#[cmdlet(verb = "Get", noun = "RustErrorInfo", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustErrorInfo {
    /// The record to read.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub record: PsObject,
}

impl Cmdlet for GetRustErrorInfo {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let record = PsErrorRecord::from_ps(&self.record)?;
        let target = if record.target.is_null() { String::new() } else { String::from_ps(&record.target)? };
        ps.write(format!("{:?}|{}|{}|{}", record.category, record.error_id, record.message, target))
    }
}

static IMPORTS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static REMOVES: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static LOADS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
static UNLOADS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The hooks whose next run fails, one bit each, as
/// `Set-RustLifecycleFailure` sets them; a run that fails clears its bit.
static FAIL_NEXT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The hook names `Get-RustLifecycle` and `Set-RustLifecycleFailure`
/// take, each with its bit in [`FAIL_NEXT`] and its count.
fn hook_by_name(name: &str) -> PsResult<(u8, &'static std::sync::atomic::AtomicI64)> {
    match name.to_ascii_lowercase().as_str() {
        "import" => Ok((1, &IMPORTS)),
        "remove" => Ok((2, &REMOVES)),
        "load" => Ok((4, &LOADS)),
        "unload" => Ok((8, &UNLOADS)),
        _ => Err(PsError::new(ErrorCategory::InvalidArgument, "NoSuchHook", format!("{name} is not a lifecycle hook; use Import, Remove, Load or Unload"))),
    }
}

/// Counts one run of the hook named `name`, and fails it when
/// `Set-RustLifecycleFailure` has set its next run to fail, with an
/// error naming System.InvalidOperationException.
fn run_hook(name: &str) -> PsResult<()> {
    let (bit, count) = hook_by_name(name)?;
    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if FAIL_NEXT.fetch_and(!bit, std::sync::atomic::Ordering::AcqRel) & bit != 0 {
        return Err(PsError::new(
            ErrorCategory::InvalidOperation,
            "HelloLifecycleFailure",
            format!("the {name} hook failed because Set-RustLifecycleFailure set it to fail"),
        )
        .with_exception("System.InvalidOperationException"));
    }
    Ok(())
}

/// The process-wide registration this loaded copy of the library makes:
/// a variable of the process's environment, standing in for a window
/// class or a named kernel object, named for the address of a static in
/// the copy's own image, which no copy loaded beside it shares.
fn registration_name() -> String {
    static ANCHOR: u8 = 0;
    format!("PWRS_HELLO_LOAD_{:x}", core::ptr::addr_of!(ANCHOR) as usize)
}

/// Sets this copy's registration, or clears it for `None`, in .NET's
/// own environment, which `$env:` and `Get-ChildItem Env:` read.
fn set_registration(value: Option<&str>) -> PsResult<()> {
    let value = match value {
        Some(text) => text.into_ps()?,
        None => PsObject::null(),
    };
    PsType::from_name("System.Environment").call_static("SetEnvironmentVariable", &[registration_name().into_ps()?, value])?;
    Ok(())
}

/// Counts the load and makes this copy's registration. Runs when the
/// module goes from imported in no runspace of the process to imported
/// in one, and in the new copy of a reloaded library.
#[on_load]
fn make_registration() -> PsResult<()> {
    run_hook("load")?;
    set_registration(Some("registered"))
}

/// Counts the import. Runs at every import of the module, in any
/// runspace.
#[on_import]
fn count_import() -> PsResult<()> {
    run_hook("import")
}

/// The last removal the removal hook ran for: 0 before any, then 1 for
/// `Remove-Module` or 2 for a closing runspace, with 4 added when it
/// names a runspace, whose `InstanceId` is in [`LAST_REMOVAL_RUNSPACE`].
/// The hooks run one at a time, and this is stored after the id.
static LAST_REMOVAL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The `InstanceId` of the runspace of the last removal, as the low and
/// high halves of its 16 bytes read as one little-endian number.
static LAST_REMOVAL_RUNSPACE: [std::sync::atomic::AtomicU64; 2] = [std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)];

/// Counts the removal and records why it ran and for which runspace.
/// Runs once for each import: at `Remove-Module`, or when the runspace
/// that imported the module closes.
#[on_remove]
fn count_remove(removal: &Removal) -> PsResult<()> {
    let id = u128::from_le_bytes(removal.runspace.map_or([0; 16], |runspace| runspace.bytes));
    LAST_REMOVAL_RUNSPACE[0].store(id as u64, std::sync::atomic::Ordering::Relaxed);
    LAST_REMOVAL_RUNSPACE[1].store((id >> 64) as u64, std::sync::atomic::Ordering::Relaxed);
    let cause = match removal.cause {
        RemovalCause::RemoveModule => 1,
        RemovalCause::RunspaceClosed => 2,
    };
    LAST_REMOVAL.store(cause | if removal.runspace.is_some() { 4 } else { 0 }, std::sync::atomic::Ordering::Release);
    run_hook("remove")
}

/// The `InstanceId` of the runspace running the command, the value the
/// removal hook is given for a removal of that runspace's import.
///
/// # Examples
/// Get-RustRunspaceId
#[cmdlet(verb = "Get", noun = "RustRunspaceId", output = ["System.Guid"])]
#[derive(Default)]
pub struct GetRustRunspaceId;

impl Cmdlet for GetRustRunspaceId {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(ps.runspace_id()?)
    }
}

/// The last removal the removal hook ran for, as `RemoveModule` or
/// `RunspaceClosed` and then the `InstanceId` of the runspace whose import
/// it removed, which an import made on a thread with no default runspace
/// leaves out. Writes nothing before the first removal.
///
/// # Examples
/// Get-RustLastRemoval
#[cmdlet(verb = "Get", noun = "RustLastRemoval", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustLastRemoval;

impl Cmdlet for GetRustLastRemoval {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let recorded = LAST_REMOVAL.load(std::sync::atomic::Ordering::Acquire);
        let cause = match recorded & 3 {
            0 => return Ok(()),
            1 => "RemoveModule",
            _closed => "RunspaceClosed",
        };
        if recorded & 4 == 0 {
            return ps.write(cause.to_string());
        }
        let low = u128::from(LAST_REMOVAL_RUNSPACE[0].load(std::sync::atomic::Ordering::Relaxed));
        let high = u128::from(LAST_REMOVAL_RUNSPACE[1].load(std::sync::atomic::Ordering::Relaxed));
        ps.write(format!("{cause} {}", PsGuid { bytes: (low | (high << 64)).to_le_bytes() }))
    }
}

/// Releases this copy's registration and counts the unload. Runs after
/// the last import in the process is removed, and in the old copy of a
/// reloaded library. A removal unloads nothing and runs no destructor,
/// so this is where the module releases what its load hook made.
#[on_unload]
fn release_registration() -> PsResult<()> {
    set_registration(None)?;
    run_hook("unload")
}

/// How many times this copy of the library has run one of its lifecycle
/// hooks: `Import` (the default), `Remove`, `Load` or `Unload`. The
/// counts live in the library, which a removal does not unload, so a
/// removal and the import after it do not reset them.
///
/// # Examples
/// Get-RustLifecycle
/// Get-RustLifecycle -Hook Remove
#[cmdlet(verb = "Get", noun = "RustLifecycle", output = ["System.Int64"])]
pub struct GetRustLifecycle {
    /// The hook whose runs to count.
    #[param(position = 0, validate_set = ["Import", "Remove", "Load", "Unload"])]
    pub hook: String,
}

impl Default for GetRustLifecycle {
    fn default() -> Self {
        GetRustLifecycle { hook: "Import".to_string() }
    }
}

impl Cmdlet for GetRustLifecycle {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let (_, count) = hook_by_name(&self.hook)?;
        ps.write(count.load(std::sync::atomic::Ordering::Relaxed))
    }
}

/// Makes the next run of one of this copy's lifecycle hooks return an
/// error with the id `HelloLifecycleFailure`, so a test can see what
/// each kind of failure does. The unload hook releases the registration
/// before it fails; the load hook fails before it makes one.
///
/// # Examples
/// Set-RustLifecycleFailure -Hook Remove
#[cmdlet(verb = "Set", noun = "RustLifecycleFailure")]
#[derive(Default)]
pub struct SetRustLifecycleFailure {
    /// The hook whose next run fails.
    #[param(mandatory, position = 0, validate_set = ["Import", "Remove", "Load", "Unload"])]
    pub hook: String,
}

impl Cmdlet for SetRustLifecycleFailure {
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        let (bit, _) = hook_by_name(&self.hook)?;
        FAIL_NEXT.fetch_or(bit, std::sync::atomic::Ordering::AcqRel);
        Ok(())
    }
}

/// Reads every object's type, `Passes` times over, by tag or by
/// name, and writes how many reads that was. The loop does nothing
/// else, so the call's wall time over that number is what one read
/// costs by that route.
///
/// # Examples
/// Measure-RustTypeReads -InputObject $items -Passes 100
/// Measure-RustTypeReads -InputObject $items -Passes 100 -ByName
#[cmdlet(verb = "Measure", noun = "RustTypeReads", output = ["System.Int64"])]
#[derive(Default)]
pub struct MeasureRustTypeReads {
    /// The objects whose types are read.
    #[param(mandatory, position = 0)]
    pub input_object: Vec<PsObject>,
    /// How many times to walk the whole collection.
    #[param(mandatory, position = 1, validate_range(1, 100000))]
    pub passes: i64,
    /// Read through `type_name` rather than `type_tag`.
    #[param]
    pub by_name: bool,
}

impl Cmdlet for MeasureRustTypeReads {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        // black_box stops each read from being optimized away. The
        // branch is on a value that does not change inside the loop.
        let mut reads: i64 = 0;
        for _ in 0..self.passes {
            for object in &self.input_object {
                if self.by_name {
                    std::hint::black_box(object.type_name()?);
                } else {
                    std::hint::black_box(object.type_tag()?);
                }
                reads += 1;
            }
        }
        ps.write(reads)
    }
}

/// Reads one property from every object, `Passes` times over, and
/// writes how many reads that was. The loop does nothing else, so the
/// call's wall time over that number is what one property read costs
/// when Rust takes it.
///
/// # Examples
/// Measure-RustPropertyReads -InputObject $items -Name Name -Passes 100
#[cmdlet(verb = "Measure", noun = "RustPropertyReads", output = ["System.Int64"])]
#[derive(Default)]
pub struct MeasureRustPropertyReads {
    /// The objects to read from.
    #[param(mandatory, position = 0)]
    pub input_object: Vec<PsObject>,
    /// The property to read from each object.
    #[param(mandatory, position = 1)]
    pub name: String,
    /// How many times to walk the whole collection.
    #[param(mandatory, position = 2, validate_range(1, 100000))]
    pub passes: i64,
}

impl Cmdlet for MeasureRustPropertyReads {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        // black_box stops the read from being optimized away, and the
        // handle it returns is dropped where it is taken: that drop is
        // part of what a read costs and stays inside the timing.
        let mut reads: i64 = 0;
        for _ in 0..self.passes {
            for object in &self.input_object {
                std::hint::black_box(object.get(&self.name)?);
                reads += 1;
            }
        }
        ps.write(reads)
    }
}

/// Reads one property off a `PSObject` by name and writes it, note
/// properties included. A name the object does not have is an error
/// rather than a null.
///
/// # Examples
/// `[pscustomobject]@{ Name = 'x' } | Get-RustProperty -Name Name`
#[cmdlet(verb = "Get", noun = "RustProperty")]
#[derive(Default)]
pub struct GetRustProperty {
    /// The object to read from.
    #[param(mandatory, value_from_pipeline)]
    pub input_object: PsObject,
    /// The property to read.
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for GetRustProperty {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write_object(&pwrs::object::property(&self.input_object, &self.name)?)
    }
}

/// Writes one record to each of the four message streams, building
/// each message only when it would go somewhere.
///
/// # Examples
/// Write-RustStreams -Message hello -Verbose
#[cmdlet(verb = "Write", noun = "RustStreams")]
#[derive(Default)]
pub struct WriteRustStreams {
    /// The text of each record.
    #[param(mandatory, position = 0)]
    pub message: String,
}

impl Cmdlet for WriteRustStreams {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        pwrs::verbose!(ps, "verbose: {}", self.message)?;
        pwrs::debug!(ps, "debug: {}", self.message)?;
        pwrs::warning!(ps, "warning: {}", self.message)?;
        pwrs::information!(ps, "information: {}", self.message)
    }
}

/// Writes text to the host the way Write-Host does, through
/// `Pipeline::write_host`, under Write-Host's own parameter names.
///
/// # Examples
/// Write-RustHost hello -ForegroundColor Green
/// Write-RustHost 'line stays open ' -NoNewline
#[cmdlet(verb = "Write", noun = "RustHost")]
#[derive(Default)]
pub struct WriteRustHost {
    /// The text written.
    #[param(mandatory, position = 0, allow_empty_string)]
    pub object: String,
    /// The text's color; the host's current one when absent.
    #[param]
    pub foreground_color: Option<pwrs::ConsoleColor>,
    /// The color behind the text; the host's current one when absent.
    #[param]
    pub background_color: Option<pwrs::ConsoleColor>,
    /// Leaves the line open.
    #[param]
    pub no_newline: bool,
}

impl Cmdlet for WriteRustHost {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write_host(&self.object, self.foreground_color, self.background_color, self.no_newline)
    }
}

/// Refuses its argument with an error naming that object as the
/// target, and its display string in the message.
#[cmdlet(verb = "Test", noun = "RustTarget")]
#[derive(Default)]
pub struct TestRustTarget {
    /// The object the error will point at.
    #[param(mandatory, position = 0)]
    pub value: PsObject,
}

impl Cmdlet for TestRustTarget {
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        let shown = pwrs::types::display_string(&self.value)?;
        Err(PsError::new(ErrorCategory::InvalidData, "TargetedFailure", format!("refusing {shown}")).with_target(self.value.clone()))
    }
}

/// Pretends to remove a thing, under the engine's confirmation.
///
/// Writes what it removed when the engine allows the change, and
/// nothing at all under `-WhatIf`.
///
/// # Examples
/// Remove-RustThing -Name cache
/// Remove-RustThing -Name cache -WhatIf
#[cmdlet(verb = "Remove", noun = "RustThing", supports_should_process, confirm_impact = "Medium", output = ["System.String"])]
#[derive(Default)]
pub struct RemoveRustThing {
    /// What to remove.
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for RemoveRustThing {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if ps.should_process(&self.name, "Remove")? {
            ps.write(format!("removed {}", self.name))?;
        }
        Ok(())
    }
}

/// Calls the confirmation form `-Form` names for each name, and writes
/// the name and the result: `Target` is
/// ShouldProcess(target), `Described` ShouldProcess(description,
/// warning, caption), `Reason` the same with the reason, `ContinueAll`
/// ShouldContinue offering Yes to All and No to All, and
/// `ContinueAllImpact` the same with a security impact.
///
/// # Examples
/// 'a', 'b' | Confirm-RustThing -Form ContinueAll
#[cmdlet(verb = "Confirm", noun = "RustThing", supports_should_process, confirm_impact = "Medium", output = ["System.String"])]
#[derive(Default)]
pub struct ConfirmRustThing {
    /// The name to confirm.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub name: String,
    /// The confirmation form to call: Target, Described, Reason,
    /// ContinueAll or ContinueAllImpact.
    #[param(mandatory)]
    pub form: String,
}

impl Cmdlet for ConfirmRustThing {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let name = &self.name;
        let (description, question) = (format!("Clearing {name}."), format!("Clear {name}?"));
        let answer = match self.form.as_str() {
            "Target" => ps.should_process_target(name)?.to_string(),
            "Described" => ps.should_process_described(&description, &question, "Clear")?.to_string(),
            "Reason" => {
                let (yes, why) = ps.should_process_reason(&description, &question, "Clear")?;
                format!("{yes} {why:?}")
            }
            "ContinueAll" => ps.should_continue_all(&question, "Clear")?.to_string(),
            "ContinueAllImpact" => ps.should_continue_all_with_impact(&question, "Clear", true)?.to_string(),
            other => return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloConfirmForm", format!("{other} is not a form; give Target, Described, Reason, ContinueAll or ContinueAllImpact"))),
        };
        ps.write(format!("{name} {answer}"))
    }
}

/// Writes the numbers 1 to `-Count` a page at a time. For
/// `supports_paging` the engine adds `-First`, `-Skip` and
/// `-IncludeTotalCount`; the cmdlet reads them and skips at the source.
/// With `-IncludeTotalCount` the count comes first, as exact as
/// `-Accuracy` says.
///
/// # Examples
/// Get-RustPage 100 -Skip 10 -First 5
/// Get-RustPage 100 -First 0 -IncludeTotalCount
#[cmdlet(
    verb = "Get",
    noun = "RustPage",
    supports_paging,
    help_uri = "https://wiki.variablyconstant.com/pwrs/",
    remoting_capability = "None",
    output = ["System.Int64"]
)]
#[derive(Default)]
pub struct GetRustPage {
    /// How many numbers there are.
    #[param(mandatory, position = 0)]
    pub count: i64,
    /// How exact the count is: 1, the default, for exact; 0 for not
    /// known; a value between them for an estimate.
    #[param]
    pub accuracy: Option<f64>,
}

impl Cmdlet for GetRustPage {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let paging = ps.paging()?;
        let total = self.count.max(0) as u64;
        if paging.include_total_count {
            ps.write_total_count(total, self.accuracy.unwrap_or(1.0))?;
        }
        for n in paging.window(total) {
            ps.write(n as i64 + 1)?;
        }
        Ok(())
    }
}

/// Reads paging without declaring `supports_paging`, which the
/// runtime refuses with an error naming the cmdlet.
#[cmdlet(verb = "Test", noun = "RustUnpaged", output = ["System.UInt64"])]
#[derive(Default)]
pub struct TestRustUnpaged;

impl Cmdlet for TestRustUnpaged {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let paging = ps.paging()?;
        ps.write(paging.first)
    }
}

/// Starts a job that counts from 1 to `-Count`, waiting `-DelayMs`
/// milliseconds after each number, and writes the job. Each number comes
/// with a verbose record and a progress record, and the half with a
/// warning. Stop-Job ends it between numbers; `-FailAfter` fails it after
/// that many.
///
/// # Examples
/// Start-RustCount 5 | Receive-Job -Wait -AutoRemoveJob
#[cmdlet(verb = "Start", noun = "RustCount", output = ["Pwrs.RustJob"])]
#[derive(Default)]
pub struct StartRustCount {
    /// The number to count to.
    #[param(mandatory, position = 0)]
    pub count: i64,
    /// Milliseconds to wait after each number.
    #[param]
    pub delay_ms: Option<i64>,
    /// The job's name; the engine's `Job<n>` without it.
    #[param]
    pub name: Option<String>,
    /// Fails the job after this many numbers.
    #[param]
    pub fail_after: Option<i64>,
    /// The .NET exception type the `-FailAfter` failure names: the job
    /// writes the failure as an error record with that exception, then
    /// fails with it as its reason.
    #[param]
    pub exception: Option<String>,
}

impl Cmdlet for StartRustCount {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let (count, fail_after, exception) = (self.count, self.fail_after, self.exception.clone());
        let delay = std::time::Duration::from_millis(self.delay_ms.map_or(0, |ms| ms.max(0) as u64));
        let job = ps.start_job(self.name.as_deref(), move |job| {
            for n in 1..=count {
                if job.stopping() {
                    return Ok(());
                }
                if fail_after == Some(n - 1) {
                    let failure = || PsError::new(ErrorCategory::InvalidResult, "HelloCountFailed", format!("failed after {} numbers", n - 1));
                    return Err(match &exception {
                        Some(type_name) => {
                            job.write_error(&failure().with_exception(type_name.clone()))?;
                            failure().with_exception(type_name.clone())
                        }
                        None => failure(),
                    });
                }
                job.write(n)?;
                pwrs::verbose!(job, "counted {n}")?;
                job.write_progress(&Progress::new(1, "Counting", format!("{n} of {count}")).with_percent((n * 100 / count.max(1)) as i32))?;
                if n == count / 2 {
                    job.warning("halfway")?;
                }
                std::thread::sleep(delay);
            }
            Ok(())
        })?;
        ps.write_object(&job)
    }
}

/// A job's work as a type: sums its numbers, says how many in the
/// information stream, and writes the total.
struct SumWork {
    numbers: Vec<i64>,
}

impl JobBody for SumWork {
    fn run(self, job: &JobContext) -> PsResult<()> {
        job.information(&format!("{} numbers", self.numbers.len()))?;
        job.write(self.numbers.iter().sum::<i64>())
    }
}

/// Starts a job, named Tally, that sums `-Numbers`, and writes the job.
///
/// # Examples
/// Start-RustTally 1, 2, 3 | Receive-Job -Wait -AutoRemoveJob
#[cmdlet(verb = "Start", noun = "RustTally", output = ["Pwrs.RustJob"])]
#[derive(Default)]
pub struct StartRustTally {
    /// The numbers to sum.
    #[param(mandatory, position = 0)]
    pub numbers: Vec<i64>,
}

impl Cmdlet for StartRustTally {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let job = ps.start_job_body(Some("Tally"), SumWork { numbers: std::mem::take(&mut self.numbers) })?;
        ps.write_object(&job)
    }
}

/// Writes the squares of 1 to `count`, to the pipeline or to a job.
fn squares(count: i64, out: &impl Streams) -> PsResult<()> {
    for n in 1..=count {
        out.write(n * n)?;
    }
    pwrs::verbose!(out, "wrote {count} squares")
}

/// Writes the squares of 1 to `-Count`. With `-AsJob` it starts a job,
/// named Squares, that writes them, and writes the job: the cmdlet
/// starts the job itself, and one function writes the squares in both.
///
/// # Examples
/// Get-RustSquares 4
/// Get-RustSquares 4 -AsJob | Receive-Job -Wait -AutoRemoveJob
#[cmdlet(verb = "Get", noun = "RustSquares", as_job, output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustSquares {
    /// How many squares.
    #[param(mandatory, position = 0)]
    pub count: i64,
}

impl Cmdlet for GetRustSquares {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let count = self.count;
        if ps.as_job()? {
            let job = ps.start_job(Some("Squares"), move |job| squares(count, job))?;
            ps.write_object(&job)
        } else {
            squares(count, ps)
        }
    }
}

/// Adds the piped numbers and writes the total once input ends, saying
/// in the information stream how many it added. A negative number is an
/// error for its record, and the others are still added. With `-AsJob`
/// the runtime runs the invocation in one job and writes the job: the
/// records go to it in order, and its running total goes on from one record
/// to the next.
///
/// # Examples
/// 1..4 | Add-RustTotal
/// 1..4 | Add-RustTotal -AsJob | Receive-Job -Wait -AutoRemoveJob
#[cmdlet(verb = "Add", noun = "RustTotal", as_job = "runtime", output = ["System.Int64"])]
#[derive(Default, Clone)]
pub struct AddRustTotal {
    /// A number to add.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub number: i64,
    total: i64,
    added: i64,
}

impl AddRustTotal {
    fn add(&mut self, out: &impl Streams) -> PsResult<()> {
        if self.number < 0 {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "HelloNegative", format!("{} is negative", self.number)));
        }
        self.total += self.number;
        self.added += 1;
        pwrs::verbose!(out, "added {}", self.number)
    }

    fn report(&self, out: &impl Streams) -> PsResult<()> {
        out.write(self.total)?;
        out.information(&format!("{} numbers", self.added))
    }
}

impl Cmdlet for AddRustTotal {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.add(ps)
    }

    fn end(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.report(ps)
    }
}

impl CmdletJob for AddRustTotal {
    fn process_job(&mut self, job: &JobContext) -> PsResult<()> {
        self.add(job)
    }

    fn end_job(&mut self, job: &JobContext) -> PsResult<()> {
        self.report(job)
    }
}

/// Adds `-Number` to the entry `-Name` of each piped ledger, which has 0
/// until then, and writes the entry's new value. With `-AsJob` the runtime
/// runs the invocation in one job, and each record's ledger reaches it as
/// a clone of the record's `PsProxy`.
///
/// # Examples
/// [Hello.Ledger]::new() | Add-RustLedgerEntry -Name rent -Number 5
/// [Hello.Ledger]::new() | Add-RustLedgerEntry -Name rent -Number 5 -AsJob | Receive-Job -Wait -AutoRemoveJob
#[cmdlet(verb = "Add", noun = "RustLedgerEntry", as_job = "runtime", output = ["System.Int64"])]
#[derive(Default, Clone)]
pub struct AddRustLedgerEntry {
    /// The ledger to add to.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub ledger: PsProxy<Ledger>,
    /// The entry's name.
    #[param(mandatory)]
    pub name: String,
    /// The number to add.
    #[param(mandatory)]
    pub number: i64,
}

impl AddRustLedgerEntry {
    fn add(&self, out: &impl Streams) -> PsResult<()> {
        let total = self.ledger.with_mut(|ledger| {
            let entry = ledger.entries.entry(self.name.clone()).or_default();
            *entry += self.number;
            *entry
        })?;
        out.write(total)
    }
}

impl Cmdlet for AddRustLedgerEntry {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.add(ps)
    }
}

impl CmdletJob for AddRustLedgerEntry {
    fn process_job(&mut self, job: &JobContext) -> PsResult<()> {
        self.add(job)
    }
}

/// One setting the process stores: its value, `None` once removed, and how
/// many times it has changed, which a removal counts too.
#[derive(Default)]
struct Setting {
    value: Option<String>,
    changes: u64,
}

/// The settings `Set-RustSetting` stores, by name, for the process.
static SETTINGS: std::sync::Mutex<std::collections::BTreeMap<String, Setting>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn settings() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Setting>> {
    SETTINGS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How many times the setting `name` has changed.
fn setting_changes(name: &str) -> u64 {
    settings().get(name).map_or(0, |setting| setting.changes)
}

/// Gives the setting `name` the value `value`, or removes it for `None`.
fn put_setting(name: &str, value: Option<String>) {
    let mut all = settings();
    let setting = all.entry(name.to_string()).or_default();
    setting.value = value;
    setting.changes += 1;
}

/// A change to a setting made in a transaction, which lands when the
/// transaction commits.
struct SettingChange {
    name: String,
    value: Option<String>,
    /// How many times the setting had changed when this change was made.
    seen: u64,
}

impl Enlistment for SettingChange {
    /// Refuses when the setting changed after this change was made, so
    /// the transaction rolls back rather than overwrite that change.
    fn prepare(&mut self) -> PsResult<()> {
        if setting_changes(&self.name) != self.seen {
            return Err(PsError::new(ErrorCategory::InvalidOperation, "HelloSettingChanged", format!("the setting {} changed after this transaction set it", self.name)));
        }
        Ok(())
    }

    fn commit(self) {
        put_setting(&self.name, self.value);
    }

    fn rollback(self) {}
}

/// Sets a setting the process stores. In Windows PowerShell, given
/// `-UseTransaction` inside `Start-Transaction`, the change lands when the
/// transaction commits: `Complete-Transaction` commits it, unless the
/// setting changed after this command, and `Undo-Transaction` drops it.
///
/// # Examples
/// Set-RustSetting -Name color -Value blue
/// Start-Transaction; Set-RustSetting color red -UseTransaction; Complete-Transaction
#[cmdlet(verb = "Set", noun = "RustSetting", supports_transactions)]
#[derive(Default)]
pub struct SetRustSetting {
    /// The setting's name.
    #[param(mandatory, position = 0)]
    pub name: String,
    /// Its new value.
    #[param(mandatory, position = 1)]
    pub value: String,
}

impl Cmdlet for SetRustSetting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        match ps.transaction()? {
            Some(transaction) => transaction.enlist(SettingChange { name: self.name.clone(), value: Some(self.value.clone()), seen: setting_changes(&self.name) }),
            None => {
                put_setting(&self.name, Some(self.value.clone()));
                Ok(())
            }
        }
    }
}

/// Removes a setting. In Windows PowerShell, given `-UseTransaction`
/// inside `Start-Transaction`, it goes when the transaction commits, and
/// stays when it rolls back.
///
/// # Examples
/// Remove-RustSetting color
#[cmdlet(verb = "Remove", noun = "RustSetting", supports_transactions)]
#[derive(Default)]
pub struct RemoveRustSetting {
    /// The setting's name.
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for RemoveRustSetting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        match ps.transaction()? {
            Some(transaction) => {
                let name = self.name.clone();
                transaction.on_complete(move || put_setting(&name, None), || {})
            }
            None => {
                put_setting(&self.name, None);
                Ok(())
            }
        }
    }
}

/// Writes a setting's value, or nothing for a setting that is not set.
///
/// # Examples
/// Get-RustSetting color
#[cmdlet(verb = "Get", noun = "RustSetting", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustSetting {
    /// The setting's name.
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for GetRustSetting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let value = settings().get(&self.name).and_then(|setting| setting.value.clone());
        match value {
            Some(value) => ps.write(value),
            None => Ok(()),
        }
    }
}

/// Reads its transaction without declaring `supports_transactions`,
/// which the runtime refuses with an error naming the cmdlet.
#[cmdlet(verb = "Test", noun = "RustUntransacted", output = ["System.Boolean"])]
#[derive(Default)]
pub struct TestRustUntransacted;

impl Cmdlet for TestRustUntransacted {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(ps.transaction()?.is_some())
    }
}

/// Reads a record by name or by id, showing the binding modifiers a
/// parameter can have.
///
/// `-Name` and `-Id` are separate parameter sets; `ByName` is the
/// default. `-Tag` binds from a property of a piped object, and any
/// leftover arguments go to `-Rest`.
#[cmdlet(verb = "Get", noun = "RustRecord", default_parameter_set = "ByName", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustRecord {
    /// Lowercase name of the record.
    #[param(mandatory, position = 0, set = "ByName", validate_not_null_or_empty, validate_pattern = "^[a-z]+$")]
    pub name: String,
    /// Numeric id of the record.
    #[param(mandatory, set = "ById")]
    pub id: i64,
    /// Bound from a `Tag` property of a piped object.
    #[param(value_from_pipeline_by_property_name)]
    pub tag: Option<String>,
    /// Everything left over on the command line.
    #[param(value_from_remaining)]
    pub rest: Vec<String>,
    /// Hidden from completion and help.
    #[param(dont_show)]
    pub internal: bool,
}

impl Cmdlet for GetRustRecord {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let subject = if self.name.is_empty() { format!("id {}", self.id) } else { format!("name {}", self.name) };
        let tag = match &self.tag {
            Some(t) => t.clone(),
            None => "none".to_string(),
        };
        ps.write(format!("{subject} tag {tag} rest {} internal {}", self.rest.join(","), self.internal))
    }
}

/// Writes a label from checked arguments, showing the validation and
/// null attributes a parameter can declare.
///
/// `-Label` takes 1 to 8 characters, `-Tag` takes 1 to 3 values,
/// `-Size` must be even, `-Owner` refuses `$null`, `-Note` must be given
/// but may be `$null`, and `-Pattern` takes wildcards, which the cmdlet
/// matches the label against.
#[cmdlet(verb = "Format", noun = "RustLabel", output = ["System.String"])]
#[derive(Default)]
pub struct FormatRustLabel {
    /// The label, 1 to 8 characters.
    #[param(mandatory, position = 0, validate_length(1, 8))]
    pub label: String,
    /// One to three tags.
    #[param(validate_count(1, 3))]
    pub tag: Vec<String>,
    /// An even size.
    #[param(validate_script = "$_ % 2 -eq 0")]
    pub size: i64,
    /// Who owns the label; never `$null`.
    #[param(validate_not_null)]
    pub owner: Option<PsObject>,
    /// A note, which must be given and may be `$null`.
    #[param(mandatory, allow_null)]
    pub note: Option<String>,
    /// A pattern the label must match, with wildcards.
    #[param(supports_wildcards)]
    pub pattern: Option<String>,
}

impl Cmdlet for FormatRustLabel {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let owner = match &self.owner {
            Some(o) => o.type_name()?,
            None => "none".to_string(),
        };
        let note = self.note.clone().unwrap_or_else(|| "null".to_string());
        let matches = match &self.pattern {
            Some(p) => {
                let wildcard = PsType::from_name("System.Management.Automation.WildcardPattern").new(&[p.as_str().into_ps()?])?;
                bool::from_ps(&wildcard.call("IsMatch", &[self.label.as_str().into_ps()?])?)?.to_string()
            }
            None => "none".to_string(),
        };
        ps.write(format!("{} tags {} size {} owner {owner} note {note} matches {matches}", self.label, self.tag.join(","), self.size))
    }
}

/// Writes the module's own name; takes no parameters.
#[cmdlet(verb = "Get", noun = "RustModuleName", output = ["System.String"], alias = ["grmn"])]
#[derive(Default)]
pub struct GetRustModuleName;

impl Cmdlet for GetRustModuleName {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write("Hello")
    }
}

/// A slot map whose methods have a collection's natural names, so
/// the generated class declares Get, Set, Call and Contains beside
/// the property getters that read its fields.
#[psclass(name = "Hello.Slots", mode = proxy)]
#[derive(Default, Clone)]
pub struct Slots {
    /// Where the slots came from.
    pub origin: String,
    /// How many slots there are.
    pub capacity: u64,
    #[psfield(skip)]
    values: Vec<i64>,
}

/// Methods a script calls on a `Hello.Slots` object.
#[psmethods]
impl Slots {
    /// The value in `index`.
    pub fn get(&self, index: u64) -> PsResult<i64> {
        match self.values.get(index as usize) {
            Some(v) => Ok(*v),
            None => Err(PsError::new(ErrorCategory::InvalidArgument, "NoSlot", format!("there is no slot {index}"))),
        }
    }

    /// Puts `value` in `index` and returns what was there.
    pub fn set(&mut self, index: u64, value: i64) -> PsResult<i64> {
        match self.values.get_mut(index as usize) {
            Some(slot) => Ok(std::mem::replace(slot, value)),
            None => Err(PsError::new(ErrorCategory::InvalidArgument, "NoSlot", format!("there is no slot {index}"))),
        }
    }

    /// True when `value` is in any slot.
    pub fn contains(&self, value: i64) -> PsResult<bool> {
        Ok(self.values.contains(&value))
    }

    /// Runs `name` over the slots: `sum` or `count`.
    pub fn call(&self, name: String) -> PsResult<i64> {
        match name.as_str() {
            "sum" => Ok(self.values.iter().sum()),
            "count" => Ok(self.values.len() as i64),
            other => Err(PsError::new(ErrorCategory::InvalidArgument, "NoSuchOp", format!("{other} is not sum or count"))),
        }
    }
}

/// Creates a slot map with `Capacity` zeroed slots.
#[cmdlet(verb = "New", noun = "RustSlots", output = ["Hello.Slots"])]
#[derive(Default)]
pub struct NewRustSlots {
    #[param(mandatory, position = 0)]
    pub origin: String,
    #[param(mandatory, validate_range(0, 4096))]
    pub capacity: u64,
}

impl Cmdlet for NewRustSlots {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Slots { origin: self.origin.clone(), capacity: self.capacity, values: vec![0; self.capacity as usize] })
    }
}

/// Creates a proxy-backed counter.
#[cmdlet(verb = "New", noun = "Counter", output = ["Hello.Counter"])]
#[derive(Default)]
pub struct NewCounter {
    #[param(mandatory, position = 0)]
    pub label: String,
    #[param]
    pub value: Option<i64>,
}

impl Cmdlet for NewCounter {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Counter { label: self.label.clone(), value: self.value.unwrap_or(0), history: Vec::new() })
    }
}

/// A note emitted as a PSObject with note properties.
#[psclass(name = "Hello.Note", mode = psobject)]
#[derive(Default, Clone)]
pub struct Note {
    pub text: String,
    pub priority: i32,
}

/// Emits a note.
#[cmdlet(verb = "Get", noun = "Note")]
#[derive(Default)]
pub struct GetNote {
    #[param(mandatory, position = 0)]
    pub text: String,
    #[param]
    pub priority: Option<i32>,
}

impl Cmdlet for GetNote {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Note { text: self.text.clone(), priority: self.priority.unwrap_or(3) })
    }
}

/// Invokes a script block with arguments and writes its output.
#[cmdlet(verb = "Invoke", noun = "RustBlock")]
#[derive(Default)]
pub struct InvokeRustBlock {
    #[param(mandatory, position = 0)]
    pub script: PsScriptBlock,
    #[param]
    pub arg: Vec<PsObject>,
}

impl Cmdlet for InvokeRustBlock {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        for out in self.script.call(ps, &self.arg)? {
            ps.write_object(&out)?;
        }
        Ok(())
    }
}

/// Passes the record a wrapper was given to the command it steps, or steps
/// the command without one when nothing was piped.
fn hand_on(step: &Option<PsSteppable>, input: &Option<PsObject>) -> PsResult<()> {
    let Some(step) = step else {
        return Err(PsError::new(ErrorCategory::InvalidOperation, "HelloNotBegun", "the wrapped command was not begun"));
    };
    match input {
        Some(record) => step.process(record),
        None => step.process_empty(),
    }
}

/// Ends the command a wrapper stepped, when it began one.
fn end_step(step: &mut Option<PsSteppable>) -> PsResult<()> {
    match step.take() {
        Some(step) => step.end(),
        None => Ok(()),
    }
}

/// Writes the first `Count` records piped to it by stepping
/// `Select-Object -First` with them. `Select-Object` stops the records
/// once it has its count, which ends this cmdlet as quietly as it ends
/// `Select-Object` itself.
#[cmdlet(verb = "Select", noun = "RustFirst", output = ["System.Object"])]
#[derive(Default)]
pub struct SelectRustFirst {
    /// How many records to write.
    #[param(mandatory, position = 0)]
    pub count: i64,
    /// A record to pass on.
    #[param(value_from_pipeline)]
    pub input_object: Option<PsObject>,
    step: Option<PsSteppable>,
}

impl Cmdlet for SelectRustFirst {
    fn begin(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.step = Some(ps.steppable("Select-Object", &[("First", self.count.into_ps()?)])?);
        Ok(())
    }
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        hand_on(&self.step, &self.input_object)
    }
    fn end(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        end_step(&mut self.step)
    }
}

/// Runs `Process` for each record piped to it by stepping
/// `ForEach-Object`, and writes what the block writes. A throw in the
/// block ends this cmdlet with the block's own exception.
#[cmdlet(verb = "Invoke", noun = "RustEach", output = ["System.Object"])]
#[derive(Default)]
pub struct InvokeRustEach {
    /// The block to run for each record, with the record as `$_`.
    #[param(mandatory, position = 0)]
    pub process: PsScriptBlock,
    /// A record to pass on.
    #[param(value_from_pipeline)]
    pub input_object: Option<PsObject>,
    step: Option<PsSteppable>,
}

impl Cmdlet for InvokeRustEach {
    fn begin(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.step = Some(ps.steppable("ForEach-Object", &[("Process", self.process.0.clone())])?);
        Ok(())
    }
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        hand_on(&self.step, &self.input_object)
    }
    fn end(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        end_step(&mut self.step)
    }
}

/// Makes the file `Path` by stepping `New-Item -ItemType File`, which
/// honors the `-WhatIf` and `-Confirm` given to this cmdlet.
#[cmdlet(verb = "New", noun = "RustFile", supports_should_process, output = ["System.IO.FileInfo"])]
#[derive(Default)]
pub struct NewRustFile {
    /// The file to make.
    #[param(mandatory, position = 0)]
    pub path: String,
    step: Option<PsSteppable>,
}

impl Cmdlet for NewRustFile {
    fn begin(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.step = Some(ps.steppable("New-Item", &[("Path", self.path.as_str().into_ps()?), ("ItemType", "File".into_ps()?)])?);
        Ok(())
    }
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        hand_on(&self.step, &None)
    }
    fn end(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        end_step(&mut self.step)
    }
}

/// Lists items as `Get-ChildItem` does, with every parameter it takes in
/// the PowerShell running it, the FileSystem provider's `-File` and
/// `-Directory` among them, and writes each item's name in upper case
/// instead of the item when `-Upper` is given.
#[cmdlet(verb = "Get", noun = "RustChildItem", wraps = "Get-ChildItem")]
#[derive(Default)]
pub struct GetRustChildItem {
    /// Writes each item's name in upper case instead of the item.
    #[param]
    pub upper: bool,
}

impl Wrapper for GetRustChildItem {
    fn output(&mut self, record: PsObject, ps: &Pipeline<'_>) -> PsResult<()> {
        if !self.upper {
            return ps.write_object(&record);
        }
        let name = String::from_ps(&record.get("Name")?)?;
        ps.write_object(&name.to_uppercase().into_ps()?)
    }
}

/// `Get-Process` with its parameter sets, as the PowerShell running it
/// declares them.
#[cmdlet(verb = "Get", noun = "RustProcess", wraps = "Get-Process")]
#[derive(Default)]
pub struct GetRustProcess {}

impl Wrapper for GetRustProcess {}

/// `New-Item`, whose `-WhatIf` and `-Confirm` are its own to honor.
#[cmdlet(verb = "New", noun = "RustItem", wraps = "New-Item")]
#[derive(Default)]
pub struct NewRustItem {}

impl Wrapper for NewRustItem {}

/// `Join-Path`, whose `-ChildPath` takes one string up to PowerShell 7.5
/// and several from 7.6.
#[cmdlet(verb = "Join", noun = "RustPath", wraps = "Join-Path")]
#[derive(Default)]
pub struct JoinRustPath {}

impl Wrapper for JoinRustPath {}

/// `Get-Command`, whose `-ExcludeModule` PowerShell 7.6 added.
#[cmdlet(verb = "Get", noun = "RustCommand", wraps = "Get-Command")]
#[derive(Default)]
pub struct GetRustCommand {}

impl Wrapper for GetRustCommand {}

/// `New-TemporaryDirectory`, which PowerShell 7.7 added: in an older
/// PowerShell the cmdlet refuses, saying so, and declares none of its
/// parameters.
#[cmdlet(verb = "New", noun = "RustTemporaryDirectory", wraps = "New-TemporaryDirectory")]
#[derive(Default)]
pub struct NewRustTemporaryDirectory {}

impl Wrapper for NewRustTemporaryDirectory {}

/// `Compress-Archive`, a function of the Microsoft.PowerShell.Archive
/// module, whose declarations `wrapped.lock.json` records as each host's
/// module declared them where it was read.
#[cmdlet(verb = "Compress", noun = "RustArchive", wraps = "Microsoft.PowerShell.Archive\\Compress-Archive")]
#[derive(Default)]
pub struct CompressRustArchive {}

impl Wrapper for CompressRustArchive {}

/// Summary of a hashtable.
#[psclass(name = "Hello.TableInfo")]
#[derive(Default, Clone)]
pub struct TableInfo {
    pub count: i64,
    pub keys: Vec<String>,
}

/// Reports the size and keys of a hashtable.
#[cmdlet(verb = "Get", noun = "RustTableInfo", output = ["Hello.TableInfo"])]
#[derive(Default)]
pub struct GetRustTableInfo {
    #[param(mandatory, position = 0)]
    pub table: PsHashtable,
}

impl Cmdlet for GetRustTableInfo {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(TableInfo { count: self.table.len()? as i64, keys: self.table.keys()? })
    }
}

/// Reads one key of a table through `PsHashtable::contains` and
/// `PsHashtable::get`, from the table as it was passed: a Hashtable, an
/// ordered dictionary or a generic dictionary, unconverted. Writes
/// `present:` or `absent:` and the value, `null` for none.
///
/// # Examples
/// Get-RustTableEntry -Table @{ a = 'one' } -Key a
#[cmdlet(verb = "Get", noun = "RustTableEntry", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustTableEntry {
    #[param(mandatory, position = 0)]
    pub table: PsObject,
    #[param(mandatory, position = 1)]
    pub key: String,
}

impl Cmdlet for GetRustTableEntry {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let table = PsHashtable::from_ps(&self.table)?;
        let presence = if table.contains(&self.key)? { "present" } else { "absent" };
        let value = table.get(&self.key)?;
        let shown = if value.is_null() { "null".to_string() } else { String::from_ps(&value)? };
        ps.write(format!("{presence}:{shown}"))
    }
}

/// Builds a hashtable from `key=value` pairs.
#[cmdlet(verb = "New", noun = "RustTable")]
#[derive(Default)]
pub struct NewRustTable {
    #[param(mandatory, position = 0)]
    pub pairs: Vec<String>,
}

impl Cmdlet for NewRustTable {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let mut map = std::collections::HashMap::new();
        for pair in &self.pairs {
            match pair.split_once('=') {
                Some((k, v)) => {
                    map.insert(k.to_string(), v.to_string());
                }
                None => {
                    return Err(PsError::new(ErrorCategory::InvalidArgument, "BadPair", format!("{pair} is not key=value")));
                }
            }
        }
        ps.write(map)
    }
}

/// Sums a byte array through a pinned borrow.
#[cmdlet(verb = "Get", noun = "RustChecksum")]
#[derive(Default)]
pub struct GetRustChecksum {
    #[param(mandatory, position = 0)]
    pub bytes: PsObject,
}

impl Cmdlet for GetRustChecksum {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let pinned = self.bytes.pin::<u8>()?;
        let sum: i64 = pinned.iter().map(|&b| b as i64).sum();
        ps.write(sum)
    }
}

/// Writes a byte array filled from Rust through one pin.
#[cmdlet(verb = "Get", noun = "RustBytes")]
#[derive(Default)]
pub struct GetRustBytes {
    #[param(mandatory, position = 0)]
    pub count: i64,
}

impl Cmdlet for GetRustBytes {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let data: Vec<u8> = (0..self.count).map(|i| i as u8).collect();
        ps.write_object(&PsObject::from_slice(&data)?)
    }
}

/// Measures input the way a compressor takes it: bytes piped whole to
/// `-InputObject`, or files piped by their `PSPath` to `-LiteralPath`.
///
/// `-InputObject` is a `PsObject` declared `byte[]` with `clr`, so the
/// binder passes a byte array on as it is and leaves a piped file to
/// `-LiteralPath`, and the bytes are read through a pin rather than
/// copied. `-Invert` flips every bit of them where they lie.
///
/// # Examples
/// , [byte[]](1, 2, 3) | Measure-RustInput
/// Get-Item notes.txt | Measure-RustInput
#[cmdlet(verb = "Measure", noun = "RustInput", default_parameter_set = "Bytes", output = ["System.String"])]
#[derive(Default)]
pub struct MeasureRustInput {
    /// The bytes to measure; an empty array is measured too.
    #[param(mandatory, position = 0, set = "Bytes", value_from_pipeline, clr = "byte[]", allow_empty_collection)]
    pub input_object: PsObject,
    /// A file, named exactly as written.
    #[param(mandatory, set = "LiteralPath", literal_path)]
    pub literal_path: String,
    /// Flip every bit of the input's bytes in place.
    #[param(set = "Bytes")]
    pub invert: bool,
}

impl Cmdlet for MeasureRustInput {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if ps.parameter_is_bound("LiteralPath") {
            return match std::path::Path::new(&self.literal_path).file_name() {
                Some(leaf) => ps.write(format!("file {}", leaf.to_string_lossy())),
                None => Err(PsError::new(ErrorCategory::InvalidArgument, "NoFileName", format!("{} names no file", self.literal_path))),
            };
        }
        let mut pinned = self.input_object.pin::<u8>()?;
        let sum: u64 = pinned.iter().map(|&b| u64::from(b)).sum();
        if self.invert {
            for b in pinned.iter_mut() {
                *b = !*b;
            }
        }
        ps.write(format!("bytes {} sum {sum}", pinned.len()))
    }
}

/// Doubles a BigInteger by way of its two's-complement bytes.
#[cmdlet(verb = "Test", noun = "RustBigInt")]
#[derive(Default)]
pub struct TestRustBigInt {
    #[param(mandatory, position = 0)]
    pub value: PsObject,
}

impl Cmdlet for TestRustBigInt {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let big = PsBigInt::from_ps(&self.value)?;
        ps.write(big.doubled())
    }
}

/// Exercises the dynamic .NET surface: an instance method, a static
/// method, and a constructor by type name. `-Round` and `-Like` pass text
/// where the .NET parameter is an enum, which converts as it does in a
/// script.
#[cmdlet(verb = "Test", noun = "RustDynamic")]
#[derive(Default)]
pub struct TestRustDynamic {
    #[param(mandatory, position = 0)]
    pub text: String,
    #[param]
    pub uri: Option<String>,
    /// A number to round half away from zero, through `[Math]::Round`
    /// called by a lowercase name with the text `AwayFromZero`.
    #[param]
    pub round: Option<f64>,
    /// A wildcard pattern to match `-Text` against without regard to
    /// case, through a `WildcardPattern` made with the text `IgnoreCase`.
    #[param]
    pub like: Option<String>,
}

impl Cmdlet for TestRustDynamic {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if let Some(uri) = &self.uri {
            let obj = PsType::from_name("System.Uri").new(&[uri.as_str().into_ps()?])?;
            return ps.write(String::from_ps(&obj.get("Host")?)?);
        }
        if let Some(value) = self.round {
            let rounded = PsType::from_name("System.Math").call_static("round", &[value.into_ps()?, "AwayFromZero".into_ps()?])?;
            return ps.write(f64::from_ps(&rounded)?);
        }
        if let Some(pattern) = &self.like {
            let wildcard = PsType::from_name("System.Management.Automation.WildcardPattern").new(&[pattern.as_str().into_ps()?, "IgnoreCase".into_ps()?])?;
            return ps.write(bool::from_ps(&wildcard.call("IsMatch", &[self.text.as_str().into_ps()?])?)?);
        }
        let upper = String::from_ps(&self.text.as_str().into_ps()?.call("ToUpper", &[])?)?;
        let len = -(self.text.chars().count() as i64);
        let abs = i64::from_ps(&PsType::from_name("System.Math").call_static("Abs", &[len.into_ps()?])?)?;
        ps.write(format!("{upper}:{abs}"))
    }
}

/// Resolves a PSPath through the session's providers. `-Path` expands
/// wildcards; `-LiteralPath` takes the string as written, has the
/// aliases `PSPath` and `LP`, and binds from a piped object's `PSPath`.
#[cmdlet(verb = "Resolve", noun = "RustPath", default_parameter_set = "Path")]
#[derive(Default)]
pub struct ResolveRustPath {
    /// A path whose wildcards the provider expands.
    #[param(mandatory, position = 0, set = "Path")]
    pub path: String,
    /// A path taken exactly as written.
    #[param(mandatory, set = "LiteralPath", literal_path)]
    pub literal_path: String,
}

impl Cmdlet for ResolveRustPath {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let literal = ps.parameter_is_bound("LiteralPath");
        let path = if literal { &self.literal_path } else { &self.path };
        for p in ps.resolve_path(path, literal)? {
            ps.write(p)?;
        }
        Ok(())
    }
}

/// Says where one input would go, with a parameter that belongs to some
/// parameter sets and not others.
///
/// `-Path` and `-LiteralPath` each name a file and `-Text` is the input
/// itself. `-Destination` belongs to the two file sets only, so the
/// binder refuses it beside `-Text`.
///
/// # Examples
/// Get-RustRoute notes.txt archive.txt
/// Get-RustRoute -Text hello
#[cmdlet(verb = "Get", noun = "RustRoute", default_parameter_set = "Path", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustRoute {
    /// A file, named with wildcards.
    #[param(mandatory, position = 0, set = "Path")]
    pub path: String,
    /// A file, named exactly as written.
    #[param(mandatory, set = "LiteralPath", literal_path)]
    pub literal_path: String,
    /// The input itself.
    #[param(mandatory, set = "Text")]
    pub text: String,
    /// Where a file would go.
    #[param(position = 1, set = ["Path", "LiteralPath"])]
    pub destination: Option<String>,
}

impl Cmdlet for GetRustRoute {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let from = if ps.parameter_is_bound("Text") {
            format!("text {}", self.text)
        } else if ps.parameter_is_bound("LiteralPath") {
            format!("literal {}", self.literal_path)
        } else {
            format!("path {}", self.path)
        };
        ps.write(format!("{from} -> {}", self.destination.as_deref().unwrap_or("none")))
    }
}

/// Reports the CLR type name of any value.
#[cmdlet(verb = "Get", noun = "RustTypeName")]
#[derive(Default)]
pub struct GetRustTypeName {
    #[param(mandatory, position = 0)]
    pub value: PsObject,
}

impl Cmdlet for GetRustTypeName {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.value.type_name()?)
    }
}

/// Writes `color:` and the name given, with completion of `-Name` over
/// five color names.
#[cmdlet(verb = "Get", noun = "RustColor", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustColor {
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for GetRustColor {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(format!("color:{}", self.name))
    }
}

const COLORS: &[&str] = &["red", "green", "blue", "crimson", "cornflowerblue"];

/// Completes `-Name` for Get-RustColor.
#[completer(cmdlet = "Get-RustColor", parameter = "Name")]
fn complete_color(ctx: &CompletionContext) -> PsResult<Vec<Completion>> {
    let prefix = ctx.word.to_lowercase();
    Ok(COLORS.iter().filter(|c| c.starts_with(&prefix)).map(|c| Completion::value(*c).with_tooltip(format!("the {c} color"))).collect())
}

/// Reads a value; the parameters it accepts depend on -Kind.
#[cmdlet(verb = "Get", noun = "RustReading")]
#[derive(Default)]
pub struct GetRustReading {
    #[param(mandatory, position = 0)]
    pub kind: String,
}

impl Cmdlet for GetRustReading {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let extra = if ps.parameter_is_bound("Unit") {
            String::from_ps(&ps.parameter("Unit")?)?
        } else {
            "none".to_string()
        };
        ps.write(format!("{}:{}", self.kind, extra))
    }
}

/// Adds a -Unit parameter only when -Kind is temperature.
#[dynamic_params(cmdlet = GetRustReading)]
fn reading_dynamic_params(bound: &PsHashtable) -> PsResult<Vec<DynamicParam>> {
    let kind = if bound.contains("Kind")? { String::from_ps(&bound.get("Kind")?)? } else { String::new() };
    if kind == "temperature" {
        Ok(vec![DynamicParam::string("Unit").with_validate_set(["C".to_string(), "F".to_string()])])
    } else {
        Ok(Vec::new())
    }
}

/// Reads a value exactly as Get-RustReading does, with no dynamic
/// parameters: `benches/dynamic_params.ps1` times the two against each
/// other to price them.
#[cmdlet(verb = "Get", noun = "RustStaticReading")]
#[derive(Default)]
pub struct GetRustStaticReading {
    #[param(mandatory, position = 0)]
    pub kind: String,
}

impl Cmdlet for GetRustStaticReading {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let extra = if ps.parameter_is_bound("Unit") {
            String::from_ps(&ps.parameter("Unit")?)?
        } else {
            "none".to_string()
        };
        ps.write(format!("{}:{}", self.kind, extra))
    }
}

/// Reads a value exactly as Get-RustReading does, with a dynamic-parameter
/// hook that adds nothing and never reads what is bound:
/// `benches/dynamic_params.ps1` prices the hook's reads against
/// Get-RustReading and the rest of the pass against Get-RustStaticReading.
#[cmdlet(verb = "Get", noun = "RustBlindReading")]
#[derive(Default)]
pub struct GetRustBlindReading {
    #[param(mandatory, position = 0)]
    pub kind: String,
}

impl Cmdlet for GetRustBlindReading {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let extra = if ps.parameter_is_bound("Unit") {
            String::from_ps(&ps.parameter("Unit")?)?
        } else {
            "none".to_string()
        };
        ps.write(format!("{}:{}", self.kind, extra))
    }
}

/// Adds no parameter and reads nothing from what is bound.
#[dynamic_params(cmdlet = GetRustBlindReading)]
fn blind_reading_dynamic_params(_bound: &PsHashtable) -> PsResult<Vec<DynamicParam>> {
    Ok(Vec::new())
}

/// Sums the numbers piped in and writes the total once.
///
/// Begin announces itself on the verbose stream, Process accumulates,
/// End writes the total.
#[cmdlet(verb = "Measure", noun = "RustTotal", output = ["System.Int64"])]
#[derive(Default)]
pub struct MeasureRustTotal {
    /// A number to add.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub value: i64,
    total: i64,
}

impl Cmdlet for MeasureRustTotal {
    fn begin(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        self.total = 0;
        ps.verbose("begin")
    }

    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        self.total += self.value;
        Ok(())
    }

    fn end(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.total)
    }
}

/// Turns `4KB`, `2MB`, `1GB` and plain numbers into a count of
/// bytes, before the binder converts the argument to `-Size`'s own
/// `long`. A value it does not recognize is returned untouched for
/// the binder to convert or refuse, and a suffix after something that
/// is not a number is refused here, which the engine reports as a
/// binding failure naming the parameter. The refusal names
/// System.FormatException, or System.OverflowException for a size past
/// a long, which is the binder's exception's inner one.
#[transform(cmdlet = "Get-RustSize", parameter = "Size")]
fn as_bytes(value: &PsObject) -> PsResult<PsObject> {
    let text = String::from_ps(value)?;
    let trimmed = text.trim();
    let (digits, scale) = match trimmed.to_ascii_uppercase() {
        t if t.ends_with("KB") => (&trimmed[..trimmed.len() - 2], 1024_i64),
        t if t.ends_with("MB") => (&trimmed[..trimmed.len() - 2], 1024 * 1024),
        t if t.ends_with("GB") => (&trimmed[..trimmed.len() - 2], 1024 * 1024 * 1024),
        _no_suffix => return value.clone().into_ps(),
    };
    match digits.trim().parse::<i64>() {
        Ok(n) => n.checked_mul(scale).ok_or_else(|| size_error(trimmed, "is more than a long can store", "System.OverflowException"))?.into_ps(),
        Err(_not_a_number) => Err(size_error(trimmed, "is not a number followed by KB, MB or GB", "System.FormatException")),
    }
}

fn size_error(given: &str, why: &str, exception: &str) -> PsError {
    PsError::new(ErrorCategory::InvalidArgument, "HelloSize", format!("{given} {why}")).with_exception(exception)
}

/// Writes the size in bytes. `-Size` is a `long`, and the transform
/// is what lets a caller write `2MB` where the engine's own suffixes
/// are not available.
///
/// # Examples
/// Get-RustSize -Size 2MB
/// Get-RustSize -Size 512
#[cmdlet(verb = "Get", noun = "RustSize", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustSize {
    /// The size, as a number or with a KB, MB or GB suffix.
    #[param(mandatory, position = 0)]
    pub size: i64,
}

impl Cmdlet for GetRustSize {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.size)
    }
}

/// Refuses an odd number. `Split-RustEven` names it with
/// `validate_with`, so the engine runs it on each argument after
/// converting it to `-Number`'s `long` and before the cmdlet sees it,
/// and its error is the binder's refusal of the argument, with the
/// System.ArgumentException the error names inside it.
fn even_only(value: &PsObject) -> PsResult<()> {
    let n = i64::from_ps(value)?;
    if n % 2 == 0 {
        Ok(())
    } else {
        Err(PsError::new(ErrorCategory::InvalidArgument, "HelloOddNumber", format!("{n} is odd; -Number takes an even number")).with_exception("System.ArgumentException"))
    }
}

/// Writes half of each even number. An odd one never reaches the
/// cmdlet: `even_only` refuses it while the argument is bound, so a
/// piped odd number is an error for that record and the others go on.
///
/// # Examples
/// Split-RustEven -Number 10
/// 2, 4, 6 | Split-RustEven
#[cmdlet(verb = "Split", noun = "RustEven", output = ["System.Int64"])]
#[derive(Default)]
pub struct SplitRustEven {
    /// An even number.
    #[param(mandatory, position = 0, value_from_pipeline, validate_with = even_only)]
    pub number: i64,
}

impl Cmdlet for SplitRustEven {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.number / 2)
    }
}

/// Turns the words `off` and `max` into 0 and 11, before the binder
/// converts the argument to `-Level`'s `long`. Any other word is refused
/// with an error that names no exception type, and anything without a
/// letter is returned untouched for the binder to convert or refuse.
#[transform(cmdlet = "Get-RustLevel", parameter = "Level")]
fn level_word(value: &PsObject) -> PsResult<PsObject> {
    let text = String::from_ps(value)?;
    match text.trim().to_ascii_lowercase().as_str() {
        "off" => 0_i64.into_ps(),
        "max" => 11_i64.into_ps(),
        word if word.chars().any(|c| c.is_ascii_alphabetic()) => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloLevelWord", format!("{word} is not a level; give a number, off or max"))),
        _number => value.clone().into_ps(),
    }
}

/// Refuses a level outside 0 to 11, with an error that names no exception
/// type and has details. `Get-RustLevel` names it with `validate_with`, so
/// its error is the binder's refusal of the argument: the binder's
/// sentence naming the parameter, then this message alone.
fn up_to_eleven(value: &PsObject) -> PsResult<()> {
    let level = i64::from_ps(value)?;
    if (0..=11).contains(&level) {
        Ok(())
    } else {
        Err(PsError::new(ErrorCategory::InvalidArgument, "HelloLevel", format!("{level} is not a level from 0 to 11")).with_details("the dial stops at 11"))
    }
}

/// Writes a level from 0 to 11, and the marks given with it. `-Level`
/// takes the words `off` and `max` for 0 and 11, and each `-Mark` is a
/// string. Every refusal is the binder's: of a word `level_word` does not
/// know, of a level `up_to_eleven` refuses, and of a mark that is no
/// string.
///
/// # Examples
/// Get-RustLevel max
/// Get-RustLevel 7 -Mark loud, clear
#[cmdlet(verb = "Get", noun = "RustLevel", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustLevel {
    /// A level from 0 to 11, or `off` or `max`.
    #[param(mandatory, position = 0, validate_with = up_to_eleven)]
    pub level: i64,
    /// Marks to write after the level, each a string.
    #[param(validate_script = "$_ -is [string]")]
    pub mark: Option<PsObject>,
}

impl Cmdlet for GetRustLevel {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        match &self.mark {
            Some(marks) => ps.write(format!("level {}: {}", self.level, String::from_ps(marks)?)),
            None => ps.write(format!("level {}", self.level)),
        }
    }
}

/// What reading one string as the caller's own object gives.
#[psclass(name = "Hello.StringReading")]
#[derive(Default, Clone)]
pub struct StringReading {
    /// The string's length in UTF-16 units.
    pub units: i64,
    /// The sum of its UTF-16 units, read where the runtime keeps them.
    pub unit_sum: i64,
    /// `RuntimeHelpers.GetHashCode` of the object the module holds, which
    /// is the caller's own string's.
    pub identity: i32,
    /// How many times the module has been handed this string object.
    pub seen: i64,
}

/// Writes the length in UTF-16 units of the string it is handed, `''`
/// included: its mandatory `[string]` parameter is declared
/// `[AllowEmptyString()]`.
///
/// # Examples
/// Measure-RustStringLength ''
#[cmdlet(verb = "Measure", noun = "RustStringLength", output = ["System.Int64"])]
#[derive(Default)]
pub struct MeasureRustStringLength {
    /// The string, read as the caller's own object.
    #[param(mandatory, position = 0, allow_empty_string)]
    pub input_object: PsString,
}

impl Cmdlet for MeasureRustStringLength {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.input_object.text()?.encode_utf16().count() as i64)
    }
}

/// Reads each string as the object the caller handed it. `-InputObject` is
/// a `[string]` parameter whose value reaches Rust as the caller's own
/// string, read in place and counted by its identity in a table that keeps
/// no string alive; `-Also` takes more strings the same way.
///
/// # Examples
/// Measure-RustString hello
/// 'one', 'two' | Measure-RustString
#[cmdlet(verb = "Measure", noun = "RustString", output = ["Hello.StringReading"])]
#[derive(Default)]
pub struct MeasureRustString {
    /// The string. A piped object that is not one binds as its text.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub input_object: PsString,
    /// More strings, each read as the first is, after it.
    #[param]
    pub also: Option<Vec<PsString>>,
}

impl Cmdlet for MeasureRustString {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(read_string(&self.input_object)?)?;
        for s in self.also.iter().flatten() {
            ps.write(read_string(s)?)?;
        }
        Ok(())
    }
}

/// The table that counts each string object the module is handed: a
/// `ConditionalWeakTable` keyed by the string, whose entry goes when its
/// string does, so it keeps no string alive.
fn strings_seen() -> PsResult<&'static PsObject> {
    static SEEN: std::sync::OnceLock<PsObject> = std::sync::OnceLock::new();
    if let Some(table) = SEEN.get() {
        return Ok(table);
    }
    let table = PsType::from_name("System.Runtime.CompilerServices.ConditionalWeakTable[string,System.Runtime.CompilerServices.StrongBox[long]]").new(&[])?;
    Ok(SEEN.get_or_init(|| table))
}

/// A `$null` element of `-Also` reads as no units, no identity and never
/// seen, since a `ConditionalWeakTable` takes no null key.
fn read_string(s: &PsString) -> PsResult<StringReading> {
    if s.is_null() {
        return Ok(StringReading::default());
    }
    let (units, unit_sum) = {
        let view = s.units()?;
        (view.len() as i64, view.iter().map(|&u| i64::from(u)).sum())
    };
    let helpers = PsType::from_name("System.Runtime.CompilerServices.RuntimeHelpers");
    let identity = i32::from_ps(&helpers.call_static("GetHashCode", &[s.object().clone()])?)?;
    let count = strings_seen()?.call("GetOrCreateValue", &[s.object().clone()])?;
    let seen = i64::from_ps(&count.get("Value")?)? + 1;
    count.set("Value", &seen.into_ps()?)?;
    Ok(StringReading { units, unit_sum, identity, seen })
}

/// Writes a table of names and values that keeps the names in the order
/// given: PowerShell 7's own OrderedHashtable, or in Windows PowerShell 5.1
/// the runtime's, a Hashtable to a script either way.
///
/// # Examples
/// New-RustOrderedTable alpha, beta, gamma one, two, three
#[cmdlet(verb = "New", noun = "RustOrderedTable", output = ["System.Collections.Hashtable"])]
#[derive(Default)]
pub struct NewRustOrderedTable {
    /// The names, in the order the table keeps.
    #[param(mandatory, position = 0)]
    pub name: Vec<String>,
    /// A value for each name.
    #[param(mandatory, position = 1)]
    pub value: Vec<PsObject>,
}

impl Cmdlet for NewRustOrderedTable {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.name.len() != self.value.len() {
            return Err(PsError::new(
                ErrorCategory::InvalidArgument,
                "HelloTableShape",
                format!("{} names and {} values; give a value for each name", self.name.len(), self.value.len()),
            ));
        }
        let table = PsHashtable::ordered()?;
        for (name, value) in self.name.iter().zip(&self.value) {
            table.set(name, value.clone())?;
        }
        ps.write(table)
    }
}

/// A traffic signal, declared to PowerShell as the enum `Hello.Signal`.
#[psenum(name = "Hello.Signal")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Signal {
    /// Stop.
    #[default]
    Red,
    /// Prepare to stop.
    Amber = 5,
    /// Go.
    Green,
}

/// Describes a signal; the engine binds the enum from its name.
#[cmdlet(verb = "Get", noun = "RustSignal", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustSignal {
    /// The current signal.
    #[param(mandatory, position = 0)]
    pub signal: Signal,
    /// The signal that follows, if given.
    #[param]
    pub next: Option<Signal>,
    /// Earlier signals.
    #[param]
    pub history: Vec<Signal>,
}

impl Cmdlet for GetRustSignal {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(format!("{:?}:{:?}:{}", self.signal, self.next, self.history.len()))
    }
}

/// Writes the signal whose underlying value is given.
#[cmdlet(verb = "ConvertTo", noun = "RustSignal", output = ["Hello.Signal"])]
#[derive(Default)]
pub struct ConvertToRustSignal {
    /// The underlying value: 0, 5, or 6.
    #[param(mandatory, position = 0)]
    pub value: i64,
}

impl Cmdlet for ConvertToRustSignal {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let signal = match self.value {
            0 => Signal::Red,
            5 => Signal::Amber,
            6 => Signal::Green,
            other => return Err(PsError::new(ErrorCategory::InvalidArgument, "NoSuchSignal", format!("{other} is not a signal value"))),
        };
        ps.write(signal)
    }
}

/// `System.ConsoleColor`, which the runtime already declares, mapped
/// onto a Rust enum rather than mirrored as a second CLR type. Only
/// the four variants this module cares about are named: a value
/// outside them is an error rather than a silent default.
#[psenum(clr = "System.ConsoleColor")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ink {
    /// `ConsoleColor.Black`.
    #[default]
    Black = 0,
    /// `ConsoleColor.DarkBlue`.
    DarkBlue = 1,
    /// `ConsoleColor.Red`.
    Red = 12,
    /// `ConsoleColor.White`.
    White = 15,
}

/// Takes a `System.ConsoleColor` the binder validated and completed
/// from the CLR type itself, and writes the one that follows it,
/// again as a real `System.ConsoleColor`.
///
/// # Examples
/// Get-RustInk -Color Red
/// (Get-RustInk -Color Black).GetType().FullName
#[cmdlet(verb = "Get", noun = "RustInk", output = ["System.ConsoleColor"])]
#[derive(Default)]
pub struct GetRustInk {
    /// The color to read.
    #[param(mandatory, position = 0)]
    pub color: Ink,
    /// Write the name and number instead of the value.
    #[param]
    pub describe: bool,
}

impl Cmdlet for GetRustInk {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.describe {
            return ps.write(format!("{:?}", self.color));
        }
        let next = match self.color {
            Ink::Black => Ink::DarkBlue,
            Ink::DarkBlue => Ink::Red,
            Ink::Red => Ink::White,
            Ink::White => Ink::Black,
        };
        ps.write(next)
    }
}

/// A light with an enum-typed field, copied into a CLR object. Its
/// `ToString()` is `Name: State`, and a null `Name` shows as nothing.
#[psclass(name = "Hello.Light", show = "{Name}: {State}")]
#[derive(Default, Clone)]
pub struct Light {
    /// Where the light stands.
    pub name: String,
    /// What it shows.
    pub state: Signal,
    /// What it showed before, if anything.
    pub previous: Option<Signal>,
}

/// Builds a light record.
#[cmdlet(verb = "New", noun = "RustLight", output = ["Hello.Light"])]
#[derive(Default)]
pub struct NewRustLight {
    #[param(mandatory, position = 0)]
    pub name: String,
    #[param(mandatory)]
    pub state: Signal,
    #[param]
    pub previous: Option<Signal>,
}

impl Cmdlet for NewRustLight {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Light { name: self.name.clone(), state: self.state, previous: self.previous })
    }
}

/// Echoes an unsigned 64-bit value and sums a list of them.
#[cmdlet(verb = "Get", noun = "RustUnsigned")]
#[derive(Default)]
pub struct GetRustUnsigned {
    /// Written back unchanged as a UInt64.
    #[param(mandatory, position = 0)]
    pub value: u64,
    /// Summed and written as a second UInt64.
    #[param]
    pub values: Vec<u64>,
}

impl Cmdlet for GetRustUnsigned {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.value)?;
        if !self.values.is_empty() {
            let total: u64 = self.values.iter().sum();
            ps.write(total)?;
        }
        Ok(())
    }
}

/// A stamped record: dates, a span, GUIDs, a character and signals,
/// copied into a CLR object.
#[psclass(name = "Hello.Stamp")]
#[derive(Default, Clone)]
pub struct Stamp {
    /// The moment, as given.
    pub at: PsDateTime,
    /// The same moment in UTC.
    pub at_utc: PsDateTime,
    /// How long it took.
    pub took: PsTimeSpan,
    /// Identity of the record.
    pub id: PsGuid,
    /// First letter of the label.
    pub initial: char,
    /// Earlier identities.
    pub history: Vec<PsGuid>,
    /// Signals seen, in order.
    pub signals: Vec<Signal>,
}

/// Builds a stamp from a date, a span, a GUID and a label.
#[cmdlet(verb = "New", noun = "RustStamp", output = ["Hello.Stamp"])]
#[derive(Default)]
pub struct NewRustStamp {
    /// The moment to stamp.
    #[param(mandatory, position = 0)]
    pub at: PsDateTime,
    /// How long it took; zero when absent.
    #[param]
    pub took: Option<PsTimeSpan>,
    /// Identity of the record.
    #[param(mandatory)]
    pub id: PsGuid,
    /// Its first letter becomes the initial.
    #[param(mandatory)]
    pub label: String,
    /// Earlier identities.
    #[param]
    pub history: Vec<PsGuid>,
    /// Signals seen.
    #[param]
    pub signals: Vec<Signal>,
}

impl Cmdlet for NewRustStamp {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let initial = match self.label.chars().next() {
            Some(c) => c,
            None => return Err(PsError::new(ErrorCategory::InvalidArgument, "EmptyLabel", "the label is empty")),
        };
        ps.write(Stamp {
            at: self.at,
            at_utc: self.at.to_utc()?,
            took: self.took.unwrap_or(PsTimeSpan::from_ticks(0)),
            id: self.id,
            initial,
            history: std::mem::take(&mut self.history),
            signals: std::mem::take(&mut self.signals),
        })
    }
}

/// Writes the date shifted by the span, with its kind unchanged, then the
/// span negated.
#[cmdlet(verb = "Add", noun = "RustTime", output = ["System.DateTime", "System.TimeSpan"])]
#[derive(Default)]
pub struct AddRustTime {
    #[param(mandatory, position = 0)]
    pub at: PsDateTime,
    #[param(mandatory, position = 1)]
    pub span: PsTimeSpan,
}

impl Cmdlet for AddRustTime {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let ticks = match self.at.ticks.checked_add(self.span.ticks) {
            Some(t) => t,
            None => return Err(PsError::new(ErrorCategory::InvalidArgument, "TimeOverflow", "the sum leaves the DateTime range")),
        };
        ps.write(PsDateTime::new(ticks, self.at.kind))?;
        ps.write(PsTimeSpan::from_ticks(-self.span.ticks))
    }
}

/// Writes a GUID's text, the GUID itself, a character, and how many
/// GUIDs were listed.
#[cmdlet(verb = "Test", noun = "RustValues")]
#[derive(Default)]
pub struct TestRustValues {
    #[param(mandatory, position = 0)]
    pub id: PsGuid,
    #[param(mandatory, position = 1)]
    pub letter: char,
    #[param]
    pub ids: Vec<PsGuid>,
}

impl Cmdlet for TestRustValues {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.id.to_string())?;
        ps.write(self.id)?;
        ps.write(self.letter)?;
        ps.write(self.ids.len() as i64)
    }
}

/// Writes `user:password-length` for a credential; with `-Reverse`
/// also a credential built in Rust whose password is reversed; with
/// `-Secret` the secret's text; with `-Proxy` `proxy user`. `-Credential`
/// is declared with `[Credential()]`, so a user name given in its place
/// binds by prompting for the password. `-Secret` and `-Proxy` given
/// `$null` read as not given.
#[cmdlet(verb = "Test", noun = "RustCredential")]
#[derive(Default)]
pub struct TestRustCredential {
    #[param(mandatory, position = 0, credential)]
    pub credential: PsCredential,
    #[param]
    pub reverse: bool,
    #[param]
    pub secret: Option<PsSecureString>,
    #[param]
    pub proxy: Option<PsCredential>,
}

impl Cmdlet for TestRustCredential {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let password = self.credential.password.reveal()?;
        ps.write(format!("{}:{}", self.credential.user_name, password.chars().count()))?;
        if self.reverse {
            let reversed: String = password.chars().rev().collect();
            ps.write(PsCredential::new(&self.credential.user_name, &reversed)?)?;
        }
        if let Some(secret) = &self.secret {
            ps.write(secret.reveal()?)?;
        }
        if let Some(proxy) = &self.proxy {
            ps.write(format!("proxy {}", proxy.user_name))?;
        }
        Ok(())
    }
}

/// A team: a lead and members, each a `Hello.Person`.
#[psclass(name = "Hello.Team")]
#[derive(Default, Clone)]
pub struct Team {
    /// Who leads.
    pub lead: Person,
    /// Everyone else.
    pub members: Vec<Person>,
    /// The note pinned to the team, when there is one.
    pub note: Option<Note>,
}

/// Builds a team from person objects.
#[cmdlet(verb = "New", noun = "RustTeam", output = ["Hello.Team"])]
#[derive(Default)]
pub struct NewRustTeam {
    #[param(mandatory, position = 0)]
    pub lead: Person,
    #[param]
    pub member: Vec<Person>,
    #[param]
    pub note: Option<Note>,
}

impl Cmdlet for NewRustTeam {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Team { lead: self.lead.clone(), members: std::mem::take(&mut self.member), note: self.note.take() })
    }
}

/// Reads a team back and writes `lead:count:note`.
#[cmdlet(verb = "Get", noun = "RustTeamSummary", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustTeamSummary {
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub team: Team,
}

impl Cmdlet for GetRustTeamSummary {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let note = match &self.team.note {
            Some(n) => n.text.clone(),
            None => "none".to_string(),
        };
        ps.write(format!("{}:{}:{}", self.team.lead.name, self.team.members.len(), note))
    }
}

/// Reads a proxy counter back into Rust and writes `label=value`.
#[cmdlet(verb = "Get", noun = "RustCounterText", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustCounterText {
    #[param(mandatory, position = 0)]
    pub counter: Counter,
}

impl Cmdlet for GetRustCounterText {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(format!("{}={}", self.counter.label, self.counter.value))
    }
}

/// Writes `count` bytes, 0 upward, as a `Memory<byte>` over Rust
/// memory (a `byte[]` copy on Windows PowerShell).
#[cmdlet(verb = "Get", noun = "RustMemory")]
#[derive(Default)]
pub struct GetRustMemory {
    #[param(mandatory, position = 0, validate_range(0, 1000000000))]
    pub count: i64,
}

impl Cmdlet for GetRustMemory {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let mut m = PsMemory::<u8>::zeroed(self.count as usize)?;
        for (i, b) in m.iter_mut().enumerate() {
            *b = i as u8;
        }
        ps.write(m)
    }
}

/// Sixteen bytes the module shares with the views it makes, standing
/// in for a mapped file: an `Arc` of it is each view's owner, so the
/// bytes outlive every view, and the module reads them through atomics
/// while managed code writes them through a view.
struct Region([std::sync::atomic::AtomicU8; 16]);

/// The one region, with the bytes 0 to 15 until a view writes it.
fn region() -> &'static std::sync::Arc<Region> {
    static REGION: std::sync::OnceLock<std::sync::Arc<Region>> = std::sync::OnceLock::new();
    REGION.get_or_init(|| std::sync::Arc::new(Region(std::array::from_fn(|i| std::sync::atomic::AtomicU8::new(i as u8)))))
}

/// The revocation `-Revocable` ties views to, or null before the first.
/// Each one is made with `Box::into_raw` and never freed, so a thread
/// that read the pointer can always clone what it points at; a revoked
/// one is replaced by compare-exchange, one allocation per revocation.
static REGION_REVOCATION: std::sync::atomic::AtomicPtr<PsRevocation> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The revocation `REGION_REVOCATION` points at.
fn revocation_at(at: *mut PsRevocation) -> Option<&'static PsRevocation> {
    // SAFETY: `at` is null or a pointer stored in REGION_REVOCATION,
    // which came from Box::into_raw and is never freed.
    unsafe { at.as_ref() }
}

/// The revocation `-Revocable` ties views to: the current one, or a
/// fresh one when there is none or it is revoked.
fn region_revocation() -> PsRevocation {
    let mut seen = REGION_REVOCATION.load(std::sync::atomic::Ordering::Acquire);
    loop {
        if let Some(current) = revocation_at(seen)
            && !current.is_revoked()
        {
            return current.clone();
        }
        let fresh = Box::into_raw(Box::new(PsRevocation::new()));
        match REGION_REVOCATION.compare_exchange(seen, fresh, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire) {
            Ok(_published) => {
                // SAFETY: `fresh` came from Box::into_raw above and is now
                // the current revocation, which is never freed.
                return unsafe { (*fresh).clone() };
            }
            Err(newer) => {
                // SAFETY: `fresh` came from Box::into_raw above and the
                // failed compare-exchange did not publish it.
                drop(unsafe { Box::from_raw(fresh) });
                seen = newer;
            }
        }
    }
}

/// Writes a view of the module's sixteen-byte region, whose owner is an
/// `Arc` of it: a `Memory<byte>` over those bytes on PowerShell 7, a
/// `ReadOnlyMemory<byte>` with `-ReadOnly`, and a `byte[]` copy on
/// Windows PowerShell.
///
/// # Examples
/// New-RustRegionView
/// New-RustRegionView -ReadOnly -Revocable
#[cmdlet(verb = "New", noun = "RustRegionView")]
#[derive(Default)]
pub struct NewRustRegionView {
    /// Write a `ReadOnlyMemory<byte>`.
    #[param]
    pub read_only: bool,
    /// Tie the view to the revocation Revoke-RustRegionView sets.
    #[param]
    pub revocable: bool,
    /// Tie the view to a revocation already set, so it is refused.
    #[param]
    pub revoked: bool,
}

impl Cmdlet for NewRustRegionView {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let owner = std::sync::Arc::clone(region());
        // An AtomicU8 has the layout of a u8, and managed writes reach
        // it as writes through the UnsafeCell it wraps.
        let bytes = owner.0.as_ptr().cast::<u8>().cast_mut();
        let view = if self.read_only { unsafe { PsMemoryView::read_only(bytes, 16, owner) } } else { unsafe { PsMemoryView::writable(bytes, 16, owner) } };
        let view = if self.revoked {
            let spent = PsRevocation::new();
            spent.revoke();
            view.revocable(&spent)
        } else if self.revocable {
            view.revocable(&region_revocation())
        } else {
            view
        };
        ps.write(view)
    }
}

/// Writes the region's sixteen bytes as the module reads them.
#[cmdlet(verb = "Get", noun = "RustRegion", output = ["System.Byte[]"])]
#[derive(Default)]
pub struct GetRustRegion {}

impl Cmdlet for GetRustRegion {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let bytes: Vec<u8> = region().0.iter().map(|b| b.load(std::sync::atomic::Ordering::Acquire)).collect();
        ps.write(bytes)
    }
}

/// Writes how many views of the region are alive: those made and not
/// yet released.
#[cmdlet(verb = "Get", noun = "RustRegionHolderCount", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustRegionHolderCount {}

impl Cmdlet for GetRustRegionHolderCount {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write((std::sync::Arc::strong_count(region()) - 1) as i64)
    }
}

/// Revokes every view made with `-Revocable` so far; the next one starts
/// a fresh revocation.
#[cmdlet(verb = "Revoke", noun = "RustRegionView")]
#[derive(Default)]
pub struct RevokeRustRegionView {}

impl Cmdlet for RevokeRustRegionView {
    fn process(&mut self, _ps: &Pipeline<'_>) -> PsResult<()> {
        if let Some(current) = revocation_at(REGION_REVOCATION.load(std::sync::atomic::Ordering::Acquire)) {
            current.revoke();
        }
        Ok(())
    }
}

/// Sums a `byte[]` bound to a `Vec<u8>` parameter.
#[cmdlet(verb = "Get", noun = "RustByteSum", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustByteSum {
    #[param(mandatory, position = 0)]
    pub bytes: Vec<u8>,
}

impl Cmdlet for GetRustByteSum {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.bytes.iter().map(|&b| b as i64).sum::<i64>())
    }
}

/// Sums a byte array that the binder passes on without converting it.
#[cmdlet(verb = "Get", noun = "RustRawByteSum", output = ["System.Int64"])]
#[derive(Default)]
pub struct GetRustRawByteSum {
    /// Declared `object`, converted to `Vec<u8>` in Rust.
    #[param(mandatory, position = 0, raw)]
    pub bytes: Vec<u8>,
}

impl Cmdlet for GetRustRawByteSum {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(self.bytes.iter().map(|&b| b as i64).sum::<i64>())
    }
}

/// Writes `count` bytes, 0 upward, as one `byte[]` from a `Vec<u8>`.
#[cmdlet(verb = "Get", noun = "RustByteRange")]
#[derive(Default)]
pub struct GetRustByteRange {
    #[param(mandatory, position = 0, validate_range(0, 1000000000))]
    pub count: i64,
}

impl Cmdlet for GetRustByteRange {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let bytes: Vec<u8> = (0..self.count).map(|i| i as u8).collect();
        ps.write(PsArray(bytes))
    }
}

/// Reserves `bytes` bytes through the fallible allocator API and writes
/// the capacity it got. A size the allocator cannot meet comes back as
/// the `PwrsOutOfMemory` error record; the infallible forms would end
/// the host process instead.
#[cmdlet(verb = "New", noun = "RustReservation", output = ["System.UInt64"])]
#[derive(Default)]
pub struct NewRustReservation {
    #[param(mandatory, position = 0)]
    pub bytes: u64,
}

impl Cmdlet for NewRustReservation {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let mut buf: Vec<u8> = Vec::new();
        buf.try_reserve_exact(self.bytes as usize)?;
        ps.write(buf.capacity() as u64)
    }
}

/// Reads the type name of `InputObject` from a thread this cmdlet
/// starts, the call a worker must not make, and writes what happened:
/// `refused: PwrsOffThread` while the thread check is on, the name when
/// it is off. With `-Attached` the worker reads it twice, first while
/// the guard `pwrs::attach_current_thread()` returns is alive and then
/// after the guard is dropped, and writes `attached` and `released`
/// before each result.
#[cmdlet(verb = "Test", noun = "RustOffThread", output = ["System.String"])]
#[derive(Default)]
pub struct TestRustOffThread {
    #[param(mandatory, position = 0)]
    pub input_object: PsObject,
    /// Reads once under `pwrs::attach_current_thread()` and once after.
    #[param]
    pub attached: bool,
}

fn off_thread_answer(answer: PsResult<String>) -> String {
    match answer {
        Ok(name) => format!("ran: {name}"),
        Err(e) => format!("refused: {}", e.error_id),
    }
}

impl Cmdlet for TestRustOffThread {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let obj = self.input_object.clone();
        let attached = self.attached;
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let answers = if attached {
                let held = {
                    let _attached = pwrs::attach_current_thread();
                    obj.type_name()
                };
                (held, Some(obj.type_name()))
            } else {
                (obj.type_name(), None)
            };
            // The receiver is gone only once the cmdlet stopped waiting.
            if let Err(unread) = sender.send(answers) {
                drop(unread);
            }
        });
        let (first, released) = match receiver.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(answers) => answers,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                return Err(PsError::new(ErrorCategory::OperationTimeout, "RustOffThreadTimedOut", "waited 60 seconds for the worker's answers"));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(PsError::new(ErrorCategory::InvalidOperation, "RustOffThreadPanic", "the worker panicked"));
            }
        };
        match released {
            None => ps.write(off_thread_answer(first)),
            Some(after) => {
                ps.write(format!("attached {}", off_thread_answer(first)))?;
                ps.write(format!("released {}", off_thread_answer(after)))
            }
        }
    }
}

/// Sums a `Double[]`, pinned in place, through the widest kernel
/// `pwrs::cpu::has` allows here, and writes the tier that ran and then
/// the sum. Every tier adds in one order, element `i` into running sum
/// `i % 8` and the eight combined in a fixed tree, so AVX-512, AVX2 and
/// scalar give the same bits.
///
/// # Examples
/// Measure-RustTieredSum -Values ([double[]](1..100))
#[cmdlet(verb = "Measure", noun = "RustTieredSum")]
#[derive(Default)]
pub struct MeasureRustTieredSum {
    /// A `Double[]`, taken without the binder's conversion so it can be pinned.
    #[param(mandatory, position = 0, raw)]
    pub values: PsObject,
}

impl Cmdlet for MeasureRustTieredSum {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let values = self.values.pin::<f64>()?;
        let (tier, lanes) = tiered_lanes(&values);
        ps.write(tier)?;
        ps.write(((lanes[0] + lanes[4]) + (lanes[2] + lanes[6])) + ((lanes[1] + lanes[5]) + (lanes[3] + lanes[7])))
    }
}

/// The eight running sums through the widest tier allowed, and its name.
fn tiered_lanes(x: &[f64]) -> (&'static str, [f64; 8]) {
    #[cfg(target_arch = "x86_64")]
    {
        use pwrs::cpu::{has, Isa};
        if has(Isa::Avx512f) {
            return ("avx512f", unsafe { lanes_avx512(x) });
        }
        if has(Isa::Avx2) {
            return ("avx2", unsafe { lanes_avx2(x) });
        }
    }
    ("scalar", lanes_scalar(x))
}

fn lanes_scalar(x: &[f64]) -> [f64; 8] {
    let mut acc = [0.0f64; 8];
    for (i, v) in x.iter().enumerate() {
        acc[i % 8] += v;
    }
    acc
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn lanes_avx2(x: &[f64]) -> [f64; 8] {
    use std::arch::x86_64::{_mm256_add_pd, _mm256_loadu_pd, _mm256_setzero_pd, _mm256_storeu_pd};
    unsafe {
        let blocks = x.len() / 8;
        let mut lo = _mm256_setzero_pd();
        let mut hi = _mm256_setzero_pd();
        for b in 0..blocks {
            let p = x.as_ptr().add(b * 8);
            lo = _mm256_add_pd(lo, _mm256_loadu_pd(p));
            hi = _mm256_add_pd(hi, _mm256_loadu_pd(p.add(4)));
        }
        let mut acc = [0.0f64; 8];
        _mm256_storeu_pd(acc.as_mut_ptr(), lo);
        _mm256_storeu_pd(acc.as_mut_ptr().add(4), hi);
        for (j, v) in x[blocks * 8..].iter().enumerate() {
            acc[j] += v;
        }
        acc
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn lanes_avx512(x: &[f64]) -> [f64; 8] {
    use std::arch::x86_64::{_mm512_add_pd, _mm512_loadu_pd, _mm512_setzero_pd, _mm512_storeu_pd};
    unsafe {
        let blocks = x.len() / 8;
        let mut v = _mm512_setzero_pd();
        for b in 0..blocks {
            v = _mm512_add_pd(v, _mm512_loadu_pd(x.as_ptr().add(b * 8)));
        }
        let mut acc = [0.0f64; 8];
        _mm512_storeu_pd(acc.as_mut_ptr(), v);
        for (j, v) in x[blocks * 8..].iter().enumerate() {
            acc[j] += v;
        }
        acc
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tiered_sum_tests {
    use super::{lanes_avx2, lanes_avx512, lanes_scalar};
    use pwrs::cpu::{detected, Isa};

    /// Lengths leaving every remainder from 0 to 7 after the eight-wide
    /// blocks, over values whose sums come out differently in another order.
    fn inputs() -> Vec<Vec<f64>> {
        [0usize, 1, 7, 8, 9, 15, 16, 17, 1003, 4099]
            .iter()
            .map(|&n| (0..n).map(|i| ((i as f64) * 0.37).sin() * 1e3 + 1.0 / (i as f64 + 1.0)).collect())
            .collect()
    }

    /// Compares, bit for bit, each vector tier the CPU and the operating
    /// system offer with the scalar one over every input, and returns the
    /// tiers compared. `detected` rather than `has`, so `PWRS_CPU_MAX`
    /// narrows nothing here.
    fn compare_detected_tiers() -> Vec<&'static str> {
        let (avx2, avx512f) = (detected(Isa::Avx2), detected(Isa::Avx512f));
        for x in inputs() {
            let want = lanes_scalar(&x).map(f64::to_bits);
            if avx2 {
                // SAFETY: the CPU and the operating system offer AVX2.
                assert_eq!(unsafe { lanes_avx2(&x) }.map(f64::to_bits), want, "avx2 at length {}", x.len());
            }
            if avx512f {
                // SAFETY: the CPU and the operating system offer AVX-512F.
                assert_eq!(unsafe { lanes_avx512(&x) }.map(f64::to_bits), want, "avx512f at length {}", x.len());
            }
        }
        let mut compared = vec!["scalar"];
        if avx2 {
            compared.push("avx2");
        }
        if avx512f {
            compared.push("avx512f");
        }
        compared
    }

    #[test]
    fn every_tier_this_machine_offers_matches_scalar() {
        compare_detected_tiers();
    }

    /// Intel SDE sets `SDE_COMMAND_LINE` for the program it runs, so this
    /// runs only under SDE and returns at once everywhere else. Run the test
    /// binary under an emulated CPU with AVX-512, `sde -spr -- <binary>`,
    /// and a machine without those extensions proves them too.
    #[test]
    fn under_sde_every_tier_matches_scalar() {
        if std::env::var_os("SDE_COMMAND_LINE").is_none() {
            return;
        }
        let compared = compare_detected_tiers();
        eprintln!("under SDE, compared with scalar: {compared:?}");
        assert_eq!(compared, ["scalar", "avx2", "avx512f"], "the emulated CPU must offer AVX2 and AVX-512F; run the test binary with sde -spr or a later CPU");
    }
}

/// One instruction-set extension as this module sees it: an x86-64
/// extension on x86-64, an AArch64 feature on AArch64.
#[psclass(name = "Hello.CpuFeature")]
#[derive(Default, Clone)]
pub struct CpuFeature {
    /// The `target_feature` name.
    pub name: String,
    /// The psABI level it belongs to on x86-64, or its feature tier on
    /// AArch64, as `PWRS_CPU_MAX` names them; `native` for one no level or
    /// tier includes.
    pub level: String,
    /// Whether this library was compiled to require it.
    pub compiled: bool,
    /// Whether the CPU and the operating system offer it.
    pub detected: bool,
    /// Whether a kernel may use it here: detected, and within `PWRS_CPU_MAX`.
    pub usable: bool,
    /// Whether the target compiles every crate with it, so the import
    /// check never withholds it under a cap.
    pub baseline: bool,
}

/// Lists the instruction-set extensions `pwrs::cpu` covers on this
/// architecture, x86-64's or AArch64's, with what this library was
/// compiled for, what the machine offers, and what a kernel may use.
///
/// # Examples
/// Get-RustCpu -Compiled
#[cmdlet(verb = "Get", noun = "RustCpu", output = ["Hello.CpuFeature"])]
#[derive(Default)]
pub struct GetRustCpu {
    /// Only the extensions this library was compiled to require.
    #[param]
    pub compiled: bool,
}

impl Cmdlet for GetRustCpu {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if cfg!(target_arch = "aarch64") {
            for f in pwrs::cpu::arm::FEATURES {
                if self.compiled && !f.compiled {
                    continue;
                }
                ps.write(CpuFeature {
                    name: f.name.to_string(),
                    level: f.tier.name().to_string(),
                    compiled: f.compiled,
                    detected: pwrs::cpu::arm::detected(f.feature),
                    usable: pwrs::cpu::arm::has(f.feature),
                    baseline: f.baseline,
                })?;
            }
            return Ok(());
        }
        for f in pwrs::cpu::FEATURES {
            if self.compiled && !f.compiled {
                continue;
            }
            ps.write(CpuFeature {
                name: f.name.to_string(),
                level: f.level.name().to_string(),
                compiled: f.compiled,
                detected: pwrs::cpu::detected(f.isa),
                usable: pwrs::cpu::has(f.isa),
                // The table puts the target's own extensions at the bottom
                // level, and only those.
                baseline: f.level == pwrs::cpu::Level::X86_64,
            })?;
        }
        Ok(())
    }
}

/// The entries an AArch64 requirement list gives every feature for one
/// operating system, as `pwrs::cpu` writes them: what the runtime's
/// import check reads after the list's marker and the system's name in a
/// library compiled for every feature. The tests give the check such a
/// list, with stand-in functions in place of the system's calls, on any
/// machine.
///
/// # Examples
/// Get-RustArmRequirement -System linux
#[cmdlet(verb = "Get", noun = "RustArmRequirement", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustArmRequirement {
    /// The operating system whose reports the entries describe.
    #[param(mandatory, position = 0, validate_set = ["linux", "windows", "macos"])]
    pub system: String,
}

impl Cmdlet for GetRustArmRequirement {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        match pwrs::cpu::arm::requirement_entries(&self.system) {
            Some(entries) => ps.write(entries),
            None => Err(PsError::new(ErrorCategory::InvalidArgument, "HelloArmSystem", format!("no AArch64 requirement list is for {}", self.system))),
        }
    }
}

/// One step of a series' plan.
#[derive(Clone, Copy, Debug)]
enum Step {
    Scale(f64),
    Shift(f64),
    Above(f64),
}

/// A lazy series of numbers. The source counts up from 0; each stage
/// that takes the series by type writes a new one whose plan has its
/// step appended. Nothing is computed until a cmdlet reads the series,
/// which runs every step over every number in one pass.
#[psclass(name = "Hello.Series", mode = proxy)]
#[derive(Clone)]
pub struct Series {
    /// How many numbers the source counts, from 0.
    pub count: u64,
    /// The plan's steps, in the order they apply.
    pub plan: Vec<String>,
    #[psfield(skip)]
    steps: Vec<Step>,
}

impl Series {
    fn push(&mut self, step: Step) {
        self.plan.push(match step {
            Step::Scale(k) => format!("scale {k}"),
            Step::Shift(k) => format!("shift {k}"),
            Step::Above(k) => format!("above {k}"),
        });
        self.steps.push(step);
    }

    /// Runs the plan over the source and passes each number that survives
    /// it to `f`, in order, until `f` returns false.
    fn run(&self, mut f: impl FnMut(f64) -> bool) {
        'numbers: for i in 0..self.count {
            let mut v = i as f64;
            for step in &self.steps {
                match *step {
                    Step::Scale(k) => v *= k,
                    Step::Shift(k) => v += k,
                    Step::Above(k) => {
                        if v.is_nan() || v <= k {
                            continue 'numbers;
                        }
                    }
                }
            }
            if !f(v) {
                break;
            }
        }
    }
}

/// Starts a series of `Count` numbers counting up from 0, with an empty
/// plan: one object standing for all of them.
///
/// # Examples
/// New-RustSeries -Count 1000000 | Add-RustSeriesStep -Scale 2 | Measure-RustSeries
#[cmdlet(verb = "New", noun = "RustSeries", output = ["Hello.Series"])]
#[derive(Default)]
pub struct NewRustSeries {
    /// How many numbers the source counts.
    #[param(mandatory, position = 0, validate_range(0, 1000000000))]
    pub count: u64,
}

impl Cmdlet for NewRustSeries {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(Series { count: self.count, plan: Vec::new(), steps: Vec::new() })
    }
}

/// Writes a new series whose plan is the given one's with the named
/// steps appended, in the order Scale, Shift, Above. The given series is
/// left as it was, and no number is computed here.
///
/// # Examples
/// New-RustSeries 10 | Add-RustSeriesStep -Scale 2 -Above 5 | Expand-RustSeries
#[cmdlet(verb = "Add", noun = "RustSeriesStep", output = ["Hello.Series"])]
#[derive(Default)]
pub struct AddRustSeriesStep {
    /// The series to extend, taken by type from the pipeline.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub series: PsProxy<Series>,
    /// Multiplies every number.
    #[param]
    pub scale: Option<f64>,
    /// Adds to every number.
    #[param]
    pub shift: Option<f64>,
    /// Lets through only the numbers greater than this.
    #[param]
    pub above: Option<f64>,
}

impl Cmdlet for AddRustSeriesStep {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        if self.scale.is_none() && self.shift.is_none() && self.above.is_none() {
            return Err(PsError::new(ErrorCategory::InvalidArgument, "NoStep", "name at least one of -Scale, -Shift and -Above"));
        }
        let mut next = self.series.with(Series::clone)?;
        if let Some(k) = self.scale {
            next.push(Step::Scale(k));
        }
        if let Some(k) = self.shift {
            next.push(Step::Shift(k));
        }
        if let Some(k) = self.above {
            next.push(Step::Above(k));
        }
        ps.write(next)
    }
}

/// Writes every number of the series after its plan, one object each:
/// the way from a series back to rows.
#[cmdlet(verb = "Expand", noun = "RustSeries", output = ["System.Double"])]
#[derive(Default)]
pub struct ExpandRustSeries {
    /// The series to read, taken by type from the pipeline.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub series: PsProxy<Series>,
}

impl Cmdlet for ExpandRustSeries {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        // The rows are written from a copy, so the series is not borrowed
        // while a command downstream runs and may reach it.
        let series = self.series.with(Series::clone)?;
        let mut written = Ok(());
        series.run(|v| match ps.write(v) {
            Ok(()) => true,
            Err(e) => {
                written = Err(e);
                false
            }
        });
        written
    }
}

/// What a series comes to after its plan.
#[psclass(name = "Hello.SeriesTotal")]
#[derive(Default, Clone)]
pub struct SeriesTotal {
    /// How many numbers survived the plan.
    pub count: u64,
    /// Their sum.
    pub sum: f64,
}

/// Counts and sums a series after its plan, in one pass, writing none
/// of its numbers.
#[cmdlet(verb = "Measure", noun = "RustSeries", output = ["Hello.SeriesTotal"])]
#[derive(Default)]
pub struct MeasureRustSeries {
    /// The series to read, taken by type from the pipeline.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub series: PsProxy<Series>,
}

impl Cmdlet for MeasureRustSeries {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let total = self.series.with(|s| {
            let mut total = SeriesTotal::default();
            s.run(|v| {
                total.count += 1;
                total.sum += v;
                true
            });
            total
        })?;
        ps.write(total)
    }
}

/// Borrows the series while `Script` runs, shared through `with` or
/// exclusive through `with_mut`, then writes `ran:` and the strings the
/// script wrote, joined by commas, or `refused:` and why.
#[cmdlet(verb = "Test", noun = "RustSeriesHold", output = ["System.String"])]
#[derive(Default)]
pub struct TestRustSeriesHold {
    /// The series to borrow.
    #[param(mandatory, position = 0)]
    pub series: PsProxy<Series>,
    /// What runs while it is borrowed.
    #[param(mandatory, position = 1)]
    pub script: PsScriptBlock,
    /// Borrow the series exclusively, as `with_mut` does.
    #[param]
    pub exclusive: bool,
}

impl Cmdlet for TestRustSeriesHold {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let script = &self.script;
        let outcome = if self.exclusive {
            self.series.with_mut(|_| script.call(ps, &[]))?
        } else {
            self.series.with(|_| script.call(ps, &[]))?
        };
        match outcome {
            Ok(out) => {
                let text = out.iter().map(String::from_ps).collect::<PsResult<Vec<String>>>()?;
                ps.write(format!("ran: {}", text.join(",")))
            }
            Err(e) => ps.write(format!("refused: {}", e.message)),
        }
    }
}

/// Writes `started` from a worker thread that then sends nothing for
/// `Seconds`, and `finished` once that time has run out. A stopped
/// pipeline reaches the silent worker through its stop signal.
#[cmdlet(verb = "Wait", noun = "RustSilence", output = ["System.String"])]
#[derive(Default)]
pub struct WaitRustSilence {
    /// How long the worker stays silent, at most 60 seconds.
    #[param(mandatory, position = 0, validate_range(1, 60))]
    pub seconds: u64,
}

impl Cmdlet for WaitRustSilence {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let quiet = std::time::Duration::from_secs(self.seconds);
        ps.stream_from_thread_until(move |tx, stop| {
            if tx.send("started".to_string()).is_err() {
                return;
            }
            let until = std::time::Instant::now() + quiet;
            while std::time::Instant::now() < until && !stop.is_set() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        })?;
        if ps.stopping() {
            return Ok(());
        }
        ps.write("finished")
    }
}

/// Writes `started`, then parks its thread until the pipeline stops, for
/// at most 60 seconds: only the stop waker it registers unparks it before
/// then, so nothing polls the stop flag. Past 60 seconds it fails.
#[cmdlet(verb = "Wait", noun = "RustStop", output = ["System.String"])]
#[derive(Default)]
pub struct WaitRustStop {}

impl Cmdlet for WaitRustStop {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let me = std::thread::current();
        let waker = ps.on_stop(move || me.unpark())?;
        ps.write("started")?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !ps.stopping() {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                drop(waker);
                return Err(PsError::new(ErrorCategory::OperationTimeout, "StopTimedOut", "waited 60 seconds for the pipeline to stop"));
            }
            std::thread::park_timeout(left);
        }
        drop(waker);
        Ok(())
    }
}

/// Values of `Hello.Ballast` not yet freed.
static BALLAST_ALIVE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// Values of `Hello.QuietBallast` not yet freed.
static QUIET_BALLAST_ALIVE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// A proxy that reports `Claimed` bytes of native memory without
/// allocating them, so a test sees what the report does to collection
/// without spending the memory.
#[psclass(name = "Hello.Ballast", mode = proxy, native_bytes = Ballast::claimed_bytes)]
pub struct Ballast {
    /// The bytes it reports.
    pub claimed: u64,
}

impl Ballast {
    fn claimed_bytes(&self) -> usize {
        self.claimed as usize
    }
}

impl Drop for Ballast {
    fn drop(&mut self) {
        BALLAST_ALIVE.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// `Hello.Ballast` without the report.
#[psclass(name = "Hello.QuietBallast", mode = proxy)]
pub struct QuietBallast {
    /// The bytes it would report.
    pub claimed: u64,
}

impl Drop for QuietBallast {
    fn drop(&mut self) {
        QUIET_BALLAST_ALIVE.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Makes one `Hello.Ballast` claiming `Megabytes`, or with `-Quiet` one
/// `Hello.QuietBallast`, and writes it.
#[cmdlet(verb = "New", noun = "RustBallast", output = ["Hello.Ballast", "Hello.QuietBallast"])]
#[derive(Default)]
pub struct NewRustBallast {
    /// The native memory it claims to own, in megabytes.
    #[param(mandatory, position = 0, validate_range(0, 65536))]
    pub megabytes: u64,
    /// Make one that reports nothing.
    #[param]
    pub quiet: bool,
}

impl Cmdlet for NewRustBallast {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        use std::sync::atomic::Ordering;
        let claimed = self.megabytes << 20;
        if self.quiet {
            QUIET_BALLAST_ALIVE.fetch_add(1, Ordering::Relaxed);
            ps.write(QuietBallast { claimed })
        } else {
            BALLAST_ALIVE.fetch_add(1, Ordering::Relaxed);
            ps.write(Ballast { claimed })
        }
    }
}

/// Changes what a ballast claims, in place through `with_mut`, and
/// writes the same object on.
#[cmdlet(verb = "Set", noun = "RustBallast", output = ["Hello.Ballast"])]
#[derive(Default)]
pub struct SetRustBallast {
    /// The ballast to change, taken by type from the pipeline.
    #[param(mandatory, position = 0, value_from_pipeline)]
    pub ballast: PsProxy<Ballast>,
    /// What it claims from now on, in megabytes.
    #[param(mandatory, validate_range(0, 65536))]
    pub megabytes: u64,
}

impl Cmdlet for SetRustBallast {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let claimed = self.megabytes << 20;
        self.ballast.with_mut(|b| b.claimed = claimed)?;
        ps.write_object(self.ballast.object())
    }
}

/// What `Measure-RustPressure` saw.
#[psclass(name = "Hello.PressureReport")]
#[derive(Default, Clone)]
pub struct PressureReport {
    /// How many objects were made.
    pub made: u64,
    /// Collections of any generation that ran while they were made.
    pub collections: i64,
    /// Of those, full collections.
    pub full_collections: i64,
    /// Values made here and not yet freed once the pending finalizers ran.
    pub alive: i64,
}

/// Makes `Count` ballast objects claiming `Megabytes` each, `Interval`
/// milliseconds apart, letting go of each at once, and with `-Within`
/// goes on making them for up to that many seconds while no collection
/// has freed one of them. Then writes how many it made, how many collections ran
/// meanwhile, of any generation and full, and how many values were left
/// once the finalizers those collections queued had run. `-Quiet` makes
/// objects that report nothing.
#[cmdlet(verb = "Measure", noun = "RustPressure", output = ["Hello.PressureReport"])]
#[derive(Default)]
pub struct MeasureRustPressure {
    /// How many objects to make.
    #[param(mandatory, position = 0, validate_range(1, 100000))]
    pub count: u64,
    /// The native memory each claims to own, in megabytes.
    #[param(mandatory, validate_range(1, 65536))]
    pub megabytes: u64,
    /// Milliseconds between one object and the next.
    #[param(validate_range(0, 1000))]
    pub interval: u64,
    /// Make objects that report nothing.
    #[param]
    pub quiet: bool,
    /// Seconds to go on making objects, one per interval, after `Count`
    /// while no collection has freed one of them, at most 60; 0 stops at
    /// `Count`.
    #[param(validate_range(0, 60))]
    pub within: u64,
}

impl Cmdlet for MeasureRustPressure {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        use std::sync::atomic::Ordering;
        let gc = PsType::from_name("System.GC");
        // Generation 0 is collected by every collection, full ones included.
        let collections = |generation: i32| -> PsResult<i64> { i64::from_ps(&gc.call_static("CollectionCount", &[generation.into_ps()?])?) };
        let alive = if self.quiet { &QUIET_BALLAST_ALIVE } else { &BALLAST_ALIVE };
        let claimed = self.megabytes << 20;
        let alive_before = alive.load(Ordering::Relaxed);
        let (any_before, full_before) = (collections(0)?, collections(2)?);
        let interval = std::time::Duration::from_millis(self.interval);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(self.within);
        let mut made = 0u64;
        loop {
            if made > 0 && !interval.is_zero() {
                std::thread::sleep(interval);
            }
            alive.fetch_add(1, Ordering::Relaxed);
            let obj = if self.quiet { QuietBallast { claimed }.into_ps()? } else { Ballast { claimed }.into_ps()? };
            drop(obj);
            made += 1;
            if made < self.count {
                continue;
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            // A collection that has begun frees what it found only once the
            // finalizers it queued have run.
            if collections(0)? > any_before {
                gc.call_static("WaitForPendingFinalizers", &[])?;
                if alive.load(Ordering::Relaxed) - alive_before < made as i64 {
                    break;
                }
            }
        }
        let report = PressureReport {
            made,
            collections: collections(0)? - any_before,
            full_collections: collections(2)? - full_before,
            alive: 0,
        };
        gc.call_static("WaitForPendingFinalizers", &[])?;
        ps.write(PressureReport { alive: alive.load(Ordering::Relaxed) - alive_before, ..report })
    }
}

/// Writes where a file the module ships beside its library is staged for
/// this process, the path `pwrs::native_file_path` returns: the module's
/// own library file, which every build ships, when `-Name` is absent.
///
/// # Examples
/// Get-HelloNativeFile
/// Get-HelloNativeFile -Name dxcompiler.dll
#[cmdlet(verb = "Get", noun = "HelloNativeFile", output = ["System.String"])]
#[derive(Default)]
pub struct GetHelloNativeFile {
    /// The file's name in `runtimes/<rid>/native`, extension included.
    #[param(position = 0)]
    pub name: Option<String>,
}

impl Cmdlet for GetHelloNativeFile {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let library = if cfg!(windows) {
            "pwrs_example_hello.dll"
        } else if cfg!(target_vendor = "apple") {
            "libpwrs_example_hello.dylib"
        } else {
            "libpwrs_example_hello.so"
        };
        let path = pwrs::native_file_path(self.name.as_deref().unwrap_or(library))?;
        ps.write(path.display().to_string())
    }
}

/// Writes where a folder the module's `libraries` table ships is staged for
/// this process, the path `pwrs::library_folder` returns.
///
/// # Examples
/// Get-HelloLibraryFolder -Name plugins
#[cmdlet(verb = "Get", noun = "HelloLibraryFolder", output = ["System.String"])]
#[derive(Default)]
pub struct GetHelloLibraryFolder {
    /// The folder's name under `runtimes/<rid>`, as its entry gives it.
    #[param(mandatory, position = 0)]
    pub name: String,
}

impl Cmdlet for GetHelloLibraryFolder {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write(pwrs::library_folder(&self.name)?.display().to_string())
    }
}

/// hello's feedback provider. After a command line that mentions a
/// greeting fails, PowerShell shows what it reports: the header names how
/// the line failed and where, the actions suggest `Get-Greeting`, and the
/// footer quotes the error's message.
#[feedback(name = "Hello", trigger = "error", description = "Suggests Get-Greeting after a command line about greetings fails")]
pub fn suggest_greeting(ctx: &FeedbackContext) -> PsResult<Option<Feedback>> {
    let Some(error) = &ctx.last_error else {
        return Ok(None);
    };
    if !ctx.command_line.to_ascii_lowercase().contains("greet") {
        return Ok(None);
    }
    let header = format!("{:?} {:?} {} at {}", ctx.trigger, error.category, error.exception_type, ctx.location);
    let actions = vec!["Get-Greeting -Name World".to_string(), format!("Get-Help Get-Greeting # after: {}", ctx.command_line)];
    Ok(Some(Feedback::new(header, actions).with_footer(error.message.clone())))
}

/// Writes the PowerShell the module runs in, as `pwrs::engine` reports it:
/// its version, its edition and the version of the .NET under it.
///
/// # Examples
/// Get-RustEngine
#[cmdlet(verb = "Get", noun = "RustEngine", output = ["System.Collections.Hashtable"])]
#[derive(Default)]
pub struct GetRustEngine {}

impl Cmdlet for GetRustEngine {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let engine = pwrs::engine();
        let table = PsHashtable::ordered()?;
        table.set("Version", engine.version.to_string().into_ps()?)?;
        table.set("Edition", format!("{:?}", engine.edition).into_ps()?)?;
        table.set("DotNet", engine.dotnet.to_string().into_ps()?)?;
        table.set("AtLeast77", engine.at_least(7, 7).into_ps()?)?;
        ps.write(table)
    }
}

/// Waits up to `Milliseconds`, at most 60 seconds, for a debugger to
/// attach to this runspace through `Debug-Runspace`, which PowerShell
/// 7.7 announces. It writes
/// `subscribed` once it listens, then a table: whether it listened
/// (`Subscribed`), whether the attach callback ran (`Attached`), and
/// what `debugger_attached` read before the wait and after it
/// (`Before`, `During`). Before 7.7 it does not listen and both reads are
/// `$null`.
///
/// # Examples
/// Wait-RustDebugAttach -Milliseconds 5000
#[cmdlet(verb = "Wait", noun = "RustDebugAttach", output = ["System.String", "System.Collections.Hashtable"])]
#[derive(Default)]
pub struct WaitRustDebugAttach {
    /// How long to wait for the attach, at most 60 seconds.
    #[param(position = 0, validate_range(0, 60000))]
    pub milliseconds: i32,
}

impl Cmdlet for WaitRustDebugAttach {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let attached = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = attached.clone();
        let me = std::thread::current();
        let subscription = ps.events()?.on_debug_attach(move || {
            seen.store(true, std::sync::atomic::Ordering::SeqCst);
            me.unpark();
        })?;
        let before = ps.debugger_attached()?;
        let subscribed = subscription.is_some();
        if subscribed {
            ps.write("subscribed")?;
            let waker = std::thread::current();
            let _stop = ps.on_stop(move || waker.unpark())?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(u64::try_from(self.milliseconds.max(0)).map_err(|e| {
                PsError::new(ErrorCategory::InvalidArgument, "HelloWaitLength", format!("{} ms: {e}", self.milliseconds))
            })?);
            while !attached.load(std::sync::atomic::Ordering::SeqCst) && !ps.stopping() {
                match deadline.checked_duration_since(std::time::Instant::now()) {
                    Some(left) if !left.is_zero() => std::thread::park_timeout(left),
                    _passed => break,
                }
            }
        }
        let during = ps.debugger_attached()?;
        drop(subscription);
        let table = PsHashtable::ordered()?;
        table.set("Subscribed", subscribed.into_ps()?)?;
        table.set("Attached", attached.load(std::sync::atomic::Ordering::SeqCst).into_ps()?)?;
        table.set("Before", before.into_ps()?)?;
        table.set("During", during.into_ps()?)?;
        ps.write(table)
    }
}

/// Waits for `child` to exit, closing its input first, and gives its
/// status and what it printed on each stream it pipes. Past 60 seconds
/// it kills the child and fails, naming `what`.
fn wait_for_helper(mut child: std::process::Child, what: &str) -> PsResult<std::process::Output> {
    drop(child.stdin.take());
    let stdout = child.stdout.take().map(read_to_end_on_a_thread);
    let stderr = child.stderr.take().map(read_to_end_on_a_thread);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            // A child that exited since try_wait refuses the kill.
            if let Err(refused) = child.kill()
                && child.try_wait()?.is_none()
            {
                return Err(refused.into());
            }
            child.wait()?;
            return Err(PsError::new(ErrorCategory::OperationTimeout, "HelloHelperTimedOut", format!("waited 60 seconds for {what} to exit")));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    Ok(std::process::Output { status, stdout: read_from(stdout)?, stderr: read_from(stderr)? })
}

/// Reads `pipe` to its end on a thread of its own, so that a child
/// filling one pipe never waits on a reader busy with the other.
fn read_to_end_on_a_thread<R: std::io::Read + Send + 'static>(mut pipe: R) -> std::thread::JoinHandle<std::io::Result<Vec<u8>>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

/// What a `read_to_end_on_a_thread` thread read, or nothing for a stream
/// the child does not pipe.
fn read_from(reader: Option<std::thread::JoinHandle<std::io::Result<Vec<u8>>>>) -> PsResult<Vec<u8>> {
    let Some(reader) = reader else {
        return Ok(Vec::new());
    };
    match reader.join() {
        Ok(read) => Ok(read?),
        Err(_panic) => Err(PsError::new(ErrorCategory::InvalidOperation, "HelloHelperReadPanic", "the thread reading a helper's output panicked")),
    }
}

/// Runs a helper executable the module ships and writes each line it
/// prints. The helper starts from the copy `pwrs::helper_path` stages
/// for this process, never from the module folder. A helper still
/// running after 60 seconds is killed, and the command fails.
///
/// # Examples
/// Invoke-HelloHelper echo hello world
/// Invoke-HelloHelper where
#[cmdlet(verb = "Invoke", noun = "HelloHelper", output = ["System.String"])]
#[derive(Default)]
pub struct InvokeHelloHelper {
    /// The helper's arguments.
    #[param(position = 0, value_from_remaining)]
    pub argument_list: Vec<String>,
    /// Which helper to run; hello-helper when absent.
    #[param]
    pub name: Option<String>,
}

impl Cmdlet for InvokeHelloHelper {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let helper = pwrs::helper_path(self.name.as_deref().unwrap_or("hello-helper"))?;
        let child = std::process::Command::new(&helper)
            .args(&self.argument_list)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let out = wait_for_helper(child, &helper.display().to_string())?;
        if !out.status.success() {
            return Err(PsError::new(
                ErrorCategory::InvalidResult,
                "HelloHelperFailed",
                format!("{} exited with {}: {}", helper.display(), out.status, String::from_utf8_lossy(&out.stderr).trim()),
            ));
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            ps.write(line.to_string())?;
        }
        Ok(())
    }
}

/// A helper `Start-HelloHelper` started, in the list `Stop-HelloHelper`
/// takes whole.
struct Started {
    child: std::process::Child,
    next: *mut Started,
}

/// The newest helper `Start-HelloHelper` started that `Stop-HelloHelper`
/// has not waited for yet, or null. Each node is pushed with
/// `Box::into_raw` by compare-exchange at the head and freed by the
/// `Stop-HelloHelper` that swapped the list out.
static STARTED_HELPERS: std::sync::atomic::AtomicPtr<Started> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

fn push_started_helper(child: std::process::Child) {
    let node = Box::into_raw(Box::new(Started { child, next: std::ptr::null_mut() }));
    let mut head = STARTED_HELPERS.load(std::sync::atomic::Ordering::Acquire);
    loop {
        // SAFETY: `node` came from Box::into_raw above and is not published
        // until the compare-exchange succeeds.
        unsafe { (*node).next = head };
        match STARTED_HELPERS.compare_exchange_weak(head, node, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire) {
            Ok(_published) => return,
            Err(newer) => head = newer,
        }
    }
}

/// Every helper started and not yet taken, in the order started, leaving
/// the list empty.
fn take_started_helpers() -> Vec<std::process::Child> {
    let mut node = STARTED_HELPERS.swap(std::ptr::null_mut(), std::sync::atomic::Ordering::AcqRel);
    let mut children = Vec::new();
    while !node.is_null() {
        // SAFETY: every node came from Box::into_raw in push_started_helper,
        // and the swap above made this call the only holder of the list.
        let started = unsafe { Box::from_raw(node) };
        node = started.next;
        children.push(started.child);
    }
    children.reverse();
    children
}

/// Starts hello-helper waiting on its standard input and writes its
/// process id. It runs until `Stop-HelloHelper` closes that input.
///
/// # Examples
/// $id = Start-HelloHelper
#[cmdlet(verb = "Start", noun = "HelloHelper", output = ["System.Int64"])]
#[derive(Default)]
pub struct StartHelloHelper;

impl Cmdlet for StartHelloHelper {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let child = std::process::Command::new(pwrs::helper_path("hello-helper")?)
            .arg("wait")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let id = i64::from(child.id());
        push_started_helper(child);
        ps.write(id)
    }
}

/// Closes the input of every helper `Start-HelloHelper` started, waits
/// for each to exit, and writes what each printed. A helper still
/// running after 60 seconds is killed, and the command fails.
///
/// # Examples
/// Stop-HelloHelper
#[cmdlet(verb = "Stop", noun = "HelloHelper", output = ["System.String"])]
#[derive(Default)]
pub struct StopHelloHelper;

impl Cmdlet for StopHelloHelper {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        for child in take_started_helpers() {
            // wait_for_helper closes the child's input first, which is
            // what the waiting helper reads to its end.
            let out = wait_for_helper(child, "hello-helper")?;
            if !out.status.success() {
                return Err(PsError::new(ErrorCategory::InvalidResult, "HelloHelperFailed", format!("hello-helper exited with {}", out.status)));
            }
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                ps.write(line.to_string())?;
            }
        }
        Ok(())
    }
}

/// Declares `Hello.Wide`, a copied class of one optional number for each
/// name it is given; its constructor, which takes one optional argument
/// for each field; and `New-RustWide`, which takes one parameter for each
/// field. The names are written once, in the call below.
macro_rules! declare_wide {
    ($($field:ident)*) => {
        /// A copied class of more optional numbers than one 64-bit word
        /// has bits for, each `$null` until it is set.
        #[psclass(name = "Hello.Wide")]
        #[derive(Default, Clone)]
        pub struct Wide {
            $(pub $field: Option<i64>,)*
        }

        /// The constructor of `Hello.Wide`.
        #[psmethods]
        impl Wide {
            /// A `Hello.Wide` whose fields are the arguments, in order. A
            /// field whose argument is left out or `$null` is `$null`.
            #[allow(clippy::too_many_arguments)]
            pub fn new($($field: Option<i64>),*) -> PsResult<Wide> {
                Ok(Wide { $($field),* })
            }
        }

        /// Writes a `Hello.Wide` whose fields are the parameters. A
        /// parameter not given on the command line takes the property of
        /// its name from an object piped in, so a `Hello.Wide` piped in is
        /// copied with what the command line changes.
        ///
        /// # Examples
        /// New-RustWide -N0 1 -N129 2
        /// [Hello.Wide]::new(1, 2) | New-RustWide -N64 3
        #[cmdlet(verb = "New", noun = "RustWide", output = ["Hello.Wide"])]
        #[derive(Default)]
        pub struct NewRustWide {
            $(
                #[param(value_from_pipeline_by_property_name)]
                pub $field: Option<i64>,
            )*
        }

        impl Cmdlet for NewRustWide {
            fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
                ps.write(Wide { $($field: self.$field),* })
            }
        }
    };
}

declare_wide!(
    n0 n1 n2 n3 n4 n5 n6 n7 n8 n9
    n10 n11 n12 n13 n14 n15 n16 n17 n18 n19
    n20 n21 n22 n23 n24 n25 n26 n27 n28 n29
    n30 n31 n32 n33 n34 n35 n36 n37 n38 n39
    n40 n41 n42 n43 n44 n45 n46 n47 n48 n49
    n50 n51 n52 n53 n54 n55 n56 n57 n58 n59
    n60 n61 n62 n63 n64 n65 n66 n67 n68 n69
    n70 n71 n72 n73 n74 n75 n76 n77 n78 n79
    n80 n81 n82 n83 n84 n85 n86 n87 n88 n89
    n90 n91 n92 n93 n94 n95 n96 n97 n98 n99
    n100 n101 n102 n103 n104 n105 n106 n107 n108 n109
    n110 n111 n112 n113 n114 n115 n116 n117 n118 n119
    n120 n121 n122 n123 n124 n125 n126 n127 n128 n129
);

/// Writes `Hello, <Name>!` once for each `-Times`, as Get-Greeting does.
/// The command is obsolete, so each call warns to use Get-Greeting, as
/// PowerShell warns of an obsolete function.
///
/// # Examples
/// Get-RustOldGreeting -Name World
#[cmdlet(verb = "Get", noun = "RustOldGreeting", output = ["System.String"], attribute(type = "System.ObsoleteAttribute", args = ["Use Get-Greeting."]))]
#[derive(Default)]
pub struct GetRustOldGreeting {
    /// Who to greet.
    #[param(mandatory, position = 0)]
    pub name: String,
    /// How many times to greet. Obsolete, so binding it warns, as
    /// PowerShell warns of any obsolete parameter.
    #[param(attribute(type = "System.ObsoleteAttribute", args = ["Pipe the name once for each greeting."]))]
    pub times: Option<i64>,
}

impl Cmdlet for GetRustOldGreeting {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        for _ in 0..self.times.unwrap_or(1) {
            ps.write(format!("Hello, {}!", self.name))?;
        }
        Ok(())
    }
}

/// Writes `<Greeting>, <Path>`: a salute to a path on the Env or Variable
/// drive.
///
/// # Examples
/// Get-RustSalute -Path Env:\PATH
/// Get-RustSalute -Path Variable:\HOME -Greeting Hi
#[cmdlet(verb = "Get", noun = "RustSalute", output = ["System.String"])]
#[derive(Default)]
pub struct GetRustSalute {
    /// A path on the Env or Variable drive; a path on any other drive is
    /// refused before the command runs.
    #[param(mandatory, position = 0, attribute(type = "System.Management.Automation.ValidateDriveAttribute", args = ["Env", "Variable"]))]
    pub path: String,
    /// The word to salute with. Help gives its default from the
    /// parameter's [PSDefaultValue].
    // The brackets are PowerShell's attribute notation, which the help
    // this text becomes shows as written, not a rustdoc link.
    #[allow(rustdoc::broken_intra_doc_links)]
    #[param(attribute(type = "System.Management.Automation.PSDefaultValueAttribute", named(Help = "Hello")))]
    pub greeting: Option<String>,
}

impl Cmdlet for GetRustSalute {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        let greeting = match &self.greeting {
            Some(g) => g.as_str(),
            None => "Hello",
        };
        ps.write(format!("{greeting}, {}", self.path))
    }
}

/// Writes `preview`. The command is experimental: PowerShell 7 has it
/// only while the experimental feature Hello.Preview is enabled, and
/// Windows PowerShell, which has no experimental features, always has it.
///
/// # Examples
/// Get-RustPreview
#[cmdlet(verb = "Get", noun = "RustPreview", output = ["System.String"], attribute(type = "System.Management.Automation.ExperimentalAttribute", args = ["Hello.Preview", "Show"]))]
#[derive(Default)]
pub struct GetRustPreview {}

impl Cmdlet for GetRustPreview {
    fn process(&mut self, ps: &Pipeline<'_>) -> PsResult<()> {
        ps.write("preview".to_string())
    }
}

/// A badge, whose class, constructor, property and method each have a
/// .NET attribute a script reads by reflection.
#[psclass(name = "Hello.Badge", mode = proxy, attribute(type = "System.ComponentModel.DescriptionAttribute", args = ["A badge with text on it."]))]
#[derive(Default, Clone)]
pub struct Badge {
    /// The text on the badge.
    #[psfield(attribute(type = "System.ComponentModel.DisplayNameAttribute", args = ["Badge text"]))]
    pub text: String,
}

/// Methods a script calls on a `Hello.Badge` object.
#[psmethods]
impl Badge {
    /// A badge reading `text`.
    #[attribute(type = "System.ComponentModel.DescriptionAttribute", args = ["Makes a badge."])]
    pub fn new(text: String) -> PsResult<Badge> {
        Ok(Badge { text })
    }

    /// The text in capitals.
    #[attribute(type = "System.ObsoleteAttribute", args = ["Read Text and change its case."])]
    pub fn shout(&self) -> PsResult<String> {
        Ok(self.text.to_uppercase())
    }
}

pwrs::export_module! {
    name: "Hello",
    cmdlets: [
        GetGreeting, MeasureRustLine, GetPerson, NewCounter, GetNote,
        InvokeRustBlock, SelectRustFirst, InvokeRustEach, NewRustFile, GetRustChildItem, GetRustProcess, NewRustItem, JoinRustPath, GetRustCommand, NewRustTemporaryDirectory, CompressRustArchive,
        GetRustTableInfo, GetRustTableEntry, NewRustTable, GetRustChecksum, GetRustBytes,
        TestRustBigInt, TestRustDynamic, ResolveRustPath, GetRustTypeName,
        GetRustColor, GetRustReading, GetRustStaticReading, GetRustBlindReading, MeasureRustTotal,
        GetRustSignal, ConvertToRustSignal, NewRustLight, GetRustUnsigned,
        NewRustStamp, AddRustTime, TestRustValues, TestRustCredential,
        NewRustTeam, GetRustTeamSummary, GetRustCounterText, GetRustMemory,
        GetRustByteSum, GetRustByteRange, GetRustRawByteSum, NewRustTicker, NewRustSlots,
        NewRustRegionView, GetRustRegion, GetRustRegionHolderCount, RevokeRustRegionView,
        GetRustModuleName, ExpandRustText, RemoveRustThing, GetRustRecord, FormatRustLabel,
        GetRustStream, TestRustTarget, WriteRustStreams, WriteRustHost, GetRustProperty,
        GetRustParallel, MeasureRustParallel, WriteRustProgress, InvokeRustWorker, InvokeRustParallelWork, GetRustParallelStats, NewRustFrame, NewRustSegment, NewRustJob, GetRustReadOnlyTable,
        MeasureRustPropertyReads, MeasureRustTypeReads, GetRustWidths, GetRustTypeTag,
        GetRustDecimalRoundTrip, MeasureRustDecimalBlock, GetRustOffset, GetRustLifecycle, SetRustLifecycleFailure, GetRustRunspaceId, GetRustLastRemoval, GetRustComposed, ReadRustHost,
        GetRustErrorInfo, GetRustInk, GetRustSize, GetRustInvocation, NewRustReservation, GetRustCpu, GetRustArmRequirement, TestRustOffThread, MeasureRustTieredSum,
        NewRustSeries, AddRustSeriesStep, ExpandRustSeries, MeasureRustSeries, TestRustSeriesHold, WaitRustSilence, WaitRustStop, MeasureRustPressure,
        NewRustBallast, SetRustBallast, InvokeHelloHelper, StartHelloHelper, StopHelloHelper, GetHelloNativeFile, GetHelloLibraryFolder, GetRustEngine, WaitRustDebugAttach, GetRustRoute, MeasureRustInput,
        SendRustEvent, GetRustApartment, NewRustByteStream, NewRustFailure, SetRustBytes, NewRustWide,
        WatchRustFolder, WatchRustFolderQueue, TestRustComDictionary, GetRustComItem, NewRustComWeakReference, InvokeRustWmiQuery, RegisterRustComEvent, GetRustComEventCount, ReceiveRustTicks, GetRustFractionValue, GetRustCelsius, MeasureRustShape, ConfirmRustThing,
        GetRustPage, TestRustUnpaged, SplitRustEven, GetRustLevel, MeasureRustString, MeasureRustStringLength, NewRustOrderedTable, StartRustCount, StartRustTally, GetRustSquares, AddRustTotal, AddRustLedgerEntry,
        SetRustSetting, RemoveRustSetting, GetRustSetting, TestRustUntransacted,
        GetRustOldGreeting, GetRustSalute, GetRustPreview,
    ],
    classes: [
        Person, Counter, Note, TableInfo, Light, Stamp, Team, Ticker, Slots, Stretch, CpuFeature,
        Series, SeriesTotal, Ballast, QuietBallast, PressureReport, Frame, Point, Segment, Job,
        Steps, Cells, Countdown, Release, Timer, EventData, Apartments, Vector, Tally,
        ByteStream, Fraction, Descending, Failure, Wide, TickArgs, Draft,
        Ledger, ReverseBinder, ConstantProvider, Temperature, Shape, Badge, StringReading,
    ],
    enums: [Signal],
    completers: [complete_color],
    transforms: [as_bytes, level_word],
    feedback: [suggest_greeting],
    dynamic_params: [GetRustReading, GetRustBlindReading],
    on_load: make_registration,
    on_import: count_import,
    on_remove: count_remove,
    on_unload: release_registration,
}

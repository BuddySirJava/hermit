//! Phase timers for `--profile`.

use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct PhaseTiming {
    pub metadata_lookup_ms: f64,
    pub resolve_ms: f64,
    pub patch_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone)]
pub struct ProfileReport {
    pub timings: PhaseTiming,
    pub nodes: usize,
    pub edges: usize,
}

impl ProfileReport {
    pub fn render(&self) -> String {
        let t = &self.timings;
        format!(
            "\
=== hermit profile ===
metadata_lookup:  {:>10.3} ms
resolve:          {:>10.3} ms
patch (I/O+ELF):  {:>10.3} ms
total:            {:>10.3} ms
graph: V={} E={}
",
            t.metadata_lookup_ms,
            t.resolve_ms,
            t.patch_ms,
            t.total_ms,
            self.nodes,
            self.edges,
        )
    }
}

#[derive(Debug)]
pub struct Profiler {
    enabled: bool,
    phase_starts: HashMap<String, Instant>,
    timings: PhaseTiming,
    wall_start: Instant,
    nodes: usize,
    edges: usize,
}

impl Profiler {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            phase_starts: HashMap::new(),
            timings: PhaseTiming::default(),
            wall_start: Instant::now(),
            nodes: 0,
            edges: 0,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn start(&mut self, phase: &str) {
        if self.enabled {
            self.phase_starts.insert(phase.to_string(), Instant::now());
        }
    }

    pub fn end(&mut self, phase: &str) {
        if !self.enabled {
            return;
        }
        if let Some(start) = self.phase_starts.remove(phase) {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            self.record_ms(phase, ms);
        }
    }

    pub fn record_ms(&mut self, phase: &str, ms: f64) {
        if !self.enabled {
            return;
        }
        match phase {
            "metadata_lookup" => self.timings.metadata_lookup_ms += ms,
            "resolve" => self.timings.resolve_ms += ms,
            "patch" => self.timings.patch_ms += ms,
            _ => {}
        }
    }

    pub fn set_graph_stats(&mut self, nodes: usize, edges: usize) {
        self.nodes = nodes;
        self.edges = edges;
    }

    pub fn finish(mut self) -> Option<ProfileReport> {
        if !self.enabled {
            return None;
        }
        self.timings.total_ms = self.wall_start.elapsed().as_secs_f64() * 1000.0;
        Some(ProfileReport {
            timings: self.timings,
            nodes: self.nodes,
            edges: self.edges,
        })
    }
}

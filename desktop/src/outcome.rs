//! Shared outcome model (M06 / RC5) and result-first queue labels (M04 / RC2).
//!
//! Ensures queue rows, inspector cards, metrics lines, and batch status summaries
//! all describe savings, unchanged outputs, growth, and failures consistently.

use crate::engine::{ImageFormat, format_bytes};

/// Semantic result classification for a queue item.
#[derive(Clone, Debug, PartialEq)]
pub enum OutcomeKind {
    Saved {
        saved_bytes: usize,
        pct: f64,
    },
    Unchanged,
    Grew {
        extra_bytes: usize,
        pct: f64,
        factor: f64,
    },
    Queued,
    Running,
    Failed(String),
}

/// Complete, UI-ready outcome for one queued or processed image.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemOutcome {
    pub kind: OutcomeKind,
    pub orig_bytes: usize,
    pub out_bytes: Option<usize>,
    pub orig_format: ImageFormat,
    pub out_format: Option<ImageFormat>,
    pub elapsed_ms: Option<u64>,
}

impl ItemOutcome {
    /// Builds an outcome from a completed optimization or conversion.
    pub fn from_done(
        orig_bytes: usize,
        out_bytes: usize,
        orig_format: ImageFormat,
        out_format: ImageFormat,
        elapsed_ms: u64,
    ) -> Self {
        let kind = if out_bytes < orig_bytes {
            let saved_bytes = orig_bytes - out_bytes;
            let pct = if orig_bytes == 0 {
                0.0
            } else {
                (saved_bytes as f64 / orig_bytes as f64) * 100.0
            };
            OutcomeKind::Saved { saved_bytes, pct }
        } else if out_bytes == orig_bytes {
            OutcomeKind::Unchanged
        } else {
            let extra_bytes = out_bytes - orig_bytes;
            let pct = if orig_bytes == 0 {
                0.0
            } else {
                (extra_bytes as f64 / orig_bytes as f64) * 100.0
            };
            let factor = if orig_bytes == 0 {
                0.0
            } else {
                out_bytes as f64 / orig_bytes as f64
            };
            OutcomeKind::Grew {
                extra_bytes,
                pct,
                factor,
            }
        };

        Self {
            kind,
            orig_bytes,
            out_bytes: Some(out_bytes),
            orig_format,
            out_format: Some(out_format),
            elapsed_ms: Some(elapsed_ms),
        }
    }

    pub fn queued(orig_bytes: usize, orig_format: ImageFormat) -> Self {
        Self {
            kind: OutcomeKind::Queued,
            orig_bytes,
            out_bytes: None,
            orig_format,
            out_format: None,
            elapsed_ms: None,
        }
    }

    pub fn running(orig_bytes: usize, orig_format: ImageFormat) -> Self {
        Self {
            kind: OutcomeKind::Running,
            orig_bytes,
            out_bytes: None,
            orig_format,
            out_format: None,
            elapsed_ms: None,
        }
    }

    pub fn failed(orig_bytes: usize, orig_format: ImageFormat, err: impl Into<String>) -> Self {
        Self {
            kind: OutcomeKind::Failed(err.into()),
            orig_bytes,
            out_bytes: None,
            orig_format,
            out_format: None,
            elapsed_ms: None,
        }
    }

    fn conversion_suffix(&self) -> String {
        match self.out_format {
            Some(out_fmt) if out_fmt != self.orig_format => {
                format!(" ({}→{})", self.orig_format.label(), out_fmt.label())
            }
            _ => String::new(),
        }
    }

    /// Result-first queue label (M04) so status and delta remain visible even at narrow widths
    /// with long filenames.
    pub fn queue_row_label(&self, name: &str) -> String {
        let conv = self.conversion_suffix();
        let size = format_bytes(self.out_bytes.unwrap_or(self.orig_bytes));

        match &self.kind {
            OutcomeKind::Saved { pct, .. } => format!("-{pct:.1}%{conv} · {size} · {name}"),
            OutcomeKind::Unchanged => format!("0% (unchanged){conv} · {size} · {name}"),
            OutcomeKind::Grew { pct, factor, .. } => {
                if *factor >= 2.0 {
                    format!("{}{conv} · {size} · {name}", format_factor(*factor))
                } else {
                    format!("+{pct:.1}%{conv} · {size} · {name}")
                }
            }
            OutcomeKind::Failed(_) => format!("Failed · {name}"),
            OutcomeKind::Running => format!("Compressing… · {name}"),
            OutcomeKind::Queued => format!("Queued · {name}"),
        }
    }

    /// Concise title for the optimized preview card header.
    pub fn inspector_card_title(&self) -> String {
        let tag = match self.out_format {
            Some(out_fmt) if out_fmt != self.orig_format => out_fmt.label(),
            _ => "Optimized",
        };
        let size = format_bytes(self.out_bytes.unwrap_or(self.orig_bytes));

        match &self.kind {
            OutcomeKind::Saved { pct, .. } => format!("{tag} · {size} (-{pct:.1}%)"),
            OutcomeKind::Unchanged => format!("{tag} · {size} (unchanged)"),
            OutcomeKind::Grew { pct, factor, .. } => {
                if *factor >= 2.0 {
                    format!("{tag} · {size} ({} larger)", format_factor(*factor))
                } else {
                    format!("{tag} · {size} (+{pct:.1}% larger)")
                }
            }
            OutcomeKind::Running => "Compressing…".to_owned(),
            OutcomeKind::Queued => "Queued".to_owned(),
            OutcomeKind::Failed(_) => "Failed".to_owned(),
        }
    }

    /// Detailed single-line summary for the inspector footer.
    pub fn inspector_metrics_line(&self, mode_label: &str, effort_label: &str) -> String {
        match &self.kind {
            OutcomeKind::Saved { saved_bytes, pct } => {
                let out = format_bytes(self.out_bytes.unwrap_or(self.orig_bytes));
                let conv = self.conversion_suffix();
                let elapsed = self
                    .elapsed_ms
                    .map(|ms| format!(" · {ms} ms"))
                    .unwrap_or_default();
                format!(
                    "{} → {out}{conv} · Saved {} (-{pct:.1}%){elapsed} · {mode_label}, {effort_label}",
                    format_bytes(self.orig_bytes),
                    format_bytes(*saved_bytes)
                )
            }
            OutcomeKind::Unchanged => {
                let out = format_bytes(self.out_bytes.unwrap_or(self.orig_bytes));
                let conv = self.conversion_suffix();
                let elapsed = self
                    .elapsed_ms
                    .map(|ms| format!(" · {ms} ms"))
                    .unwrap_or_default();
                format!(
                    "{} → {out}{conv} · Unchanged (0 B saved){elapsed} · {mode_label}, {effort_label}",
                    format_bytes(self.orig_bytes)
                )
            }
            OutcomeKind::Grew {
                extra_bytes,
                pct,
                factor,
            } => {
                let out = format_bytes(self.out_bytes.unwrap_or(self.orig_bytes));
                let conv = self.conversion_suffix();
                let elapsed = self
                    .elapsed_ms
                    .map(|ms| format!(" · {ms} ms"))
                    .unwrap_or_default();
                let delta = if *factor >= 2.0 {
                    format!(
                        "Larger by {} ({})",
                        format_bytes(*extra_bytes),
                        format_factor(*factor)
                    )
                } else {
                    format!("Larger by {} (+{pct:.1}%)", format_bytes(*extra_bytes))
                };
                format!(
                    "{} → {out}{conv} · {delta}{elapsed} · {mode_label}, {effort_label}",
                    format_bytes(self.orig_bytes)
                )
            }
            OutcomeKind::Running => format!("Compressing ({mode_label}, {effort_label})…"),
            OutcomeKind::Queued => format!("Queued ({mode_label}, {effort_label})"),
            OutcomeKind::Failed(err) => format!("Failed: {err}"),
        }
    }
}

/// Formats a growth multiplier cleanly without misleading huge percentages (e.g. `196×`, `2.5×`).
fn format_factor(factor: f64) -> String {
    if factor >= 10.0 || (factor - factor.round()).abs() < 0.05 {
        format!("{factor:.0}×")
    } else {
        format!("{factor:.1}×")
    }
}

/// Compact batch summary for the Auto mode bottom bar: keeps zero-error batches concise
/// (`5 files · saved 146.1 KB (-45.9%)`), while always surfacing non-zero failure/skip counts.
pub fn compact_batch_summary(
    ok: usize,
    failed: usize,
    skipped: usize,
    orig_total: usize,
    opt_total: usize,
) -> String {
    let mut parts = Vec::new();
    let files_word = if ok == 1 { "file" } else { "files" };
    if ok > 0 {
        if opt_total < orig_total {
            let saved = orig_total - opt_total;
            let pct = if orig_total > 0 {
                (saved as f64 / orig_total as f64) * 100.0
            } else {
                0.0
            };
            parts.push(format!(
                "{ok} {files_word} · saved {} (-{pct:.1}%)",
                format_bytes(saved)
            ));
        } else if opt_total == orig_total {
            parts.push(format!("{ok} {files_word} · unchanged"));
        } else {
            let grown = opt_total - orig_total;
            parts.push(format!(
                "{ok} {files_word} · larger by {}",
                format_bytes(grown)
            ));
        }
    }
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    if parts.is_empty() {
        "No files processed".to_owned()
    } else {
        parts.join(" · ")
    }
}

/// Batch completion status line that ALWAYS reports successes, failures, and skips together.
pub fn batch_status_summary(
    ok: usize,
    failed: usize,
    skipped: usize,
    orig_total: usize,
    opt_total: usize,
) -> String {
    let mut parts = vec![format!("Processed {ok} file(s)")];

    if ok > 0 {
        if opt_total < orig_total {
            let saved = orig_total - opt_total;
            if orig_total > 0 {
                let pct = (saved as f64 / orig_total as f64) * 100.0;
                parts.push(format!("saved {} (-{pct:.1}%)", format_bytes(saved)));
            } else {
                parts.push(format!("saved {}", format_bytes(saved)));
            }
        } else if opt_total == orig_total {
            parts.push("unchanged (0 B delta)".to_owned());
        } else {
            let extra = opt_total - orig_total;
            if orig_total > 0 {
                let factor = opt_total as f64 / orig_total as f64;
                if factor >= 2.0 {
                    parts.push(format!(
                        "larger by {} ({})",
                        format_bytes(extra),
                        format_factor(factor)
                    ));
                } else {
                    let pct = (extra as f64 / orig_total as f64) * 100.0;
                    parts.push(format!("larger by {} (+{pct:.1}%)", format_bytes(extra)));
                }
            } else {
                parts.push(format!("larger by {}", format_bytes(extra)));
            }
        }
    }

    parts.push(format!("{failed} failed"));
    parts.push(format!("{skipped} skipped"));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_same_format_outcome_and_labels() {
        let orig = 108_385; // ~105.8 KB
        let opt = 27_955; // 27.3 KB -> -74.2%
        let o = ItemOutcome::from_done(orig, opt, ImageFormat::Png, ImageFormat::Png, 42);

        assert!(matches!(o.kind, OutcomeKind::Saved { .. }));
        assert_eq!(
            o.queue_row_label("ui-menus-dark.png"),
            "-74.2% · 27.3 KB · ui-menus-dark.png"
        );
        assert_eq!(o.inspector_card_title(), "Optimized · 27.3 KB (-74.2%)");
        assert!(o.inspector_metrics_line("UI Smart", "Balanced").contains("Saved"));
        assert!(o.inspector_metrics_line("UI Smart", "Balanced").contains("42 ms"));
    }

    #[test]
    fn saved_cross_format_includes_conversion_tag() {
        let orig = 184_122;
        let opt = 75_674; // 73.9 KB -> -58.9%
        let o = ItemOutcome::from_done(orig, opt, ImageFormat::Gif, ImageFormat::Apng, 120);

        assert_eq!(
            o.queue_row_label("pixel-font.gif"),
            "-58.9% (GIF→APNG) · 73.9 KB · pixel-font.gif"
        );
        assert_eq!(o.inspector_card_title(), "APNG · 73.9 KB (-58.9%)");
        let metrics = o.inspector_metrics_line("Lossless", "Max");
        assert!(metrics.contains("(GIF→APNG)"), "{metrics}");
        assert!(metrics.contains("Lossless, Max"), "{metrics}");
    }

    #[test]
    fn unchanged_outcome_and_labels() {
        let size = 12 * 1024;
        let o = ItemOutcome::from_done(size, size, ImageFormat::Png, ImageFormat::Png, 15);

        assert_eq!(o.kind, OutcomeKind::Unchanged);
        assert_eq!(
            o.queue_row_label("icon.png"),
            "0% (unchanged) · 12.0 KB · icon.png"
        );
        assert_eq!(o.inspector_card_title(), "Optimized · 12.0 KB (unchanged)");
        assert!(
            o.inspector_metrics_line("Lossless", "Balanced")
                .contains("Unchanged (0 B saved)")
        );
    }

    #[test]
    fn large_cross_format_growth_uses_multiplier_not_huge_pct() {
        let orig = 988;
        let opt = 193_843; // 189.3 KB, ~196.2x
        let o = ItemOutcome::from_done(orig, opt, ImageFormat::Svg, ImageFormat::Webp, 300);

        assert!(matches!(o.kind, OutcomeKind::Grew { .. }));
        let row = o.queue_row_label("anim-press.svg");
        assert_eq!(row, "196× (SVG→WebP) · 189.3 KB · anim-press.svg");
        assert!(!row.contains('%'), "must not show huge percentage: {row}");
        assert_eq!(o.inspector_card_title(), "WebP · 189.3 KB (196× larger)");
        let metrics = o.inspector_metrics_line("UI Smart", "Balanced");
        assert!(metrics.contains("Larger by"), "{metrics}");
        assert!(metrics.contains("196×"), "{metrics}");
    }

    #[test]
    fn small_growth_uses_signed_percentage() {
        let orig = 41_000;
        let opt = 46_080; // 45.0 KB, +12.4%
        let o = ItemOutcome::from_done(orig, opt, ImageFormat::Png, ImageFormat::Webp, 25);

        assert!(matches!(o.kind, OutcomeKind::Grew { .. }));
        assert_eq!(
            o.queue_row_label("photo.png"),
            "+12.4% (PNG→WebP) · 45.0 KB · photo.png"
        );
        assert_eq!(o.inspector_card_title(), "WebP · 45.0 KB (+12.4% larger)");
        assert!(
            o.inspector_metrics_line("Lossy", "Fast")
                .contains("+12.4%")
        );
    }

    #[test]
    fn queued_running_and_failed_labels_are_result_first() {
        let q = ItemOutcome::queued(2048, ImageFormat::Png);
        let r = ItemOutcome::running(2048, ImageFormat::Png);
        let f = ItemOutcome::failed(2048, ImageFormat::Png, "Corrupt CRC");

        assert_eq!(q.queue_row_label("photo.png"), "Queued · photo.png");
        assert_eq!(r.queue_row_label("photo.png"), "Compressing… · photo.png");
        assert_eq!(f.queue_row_label("corrupt.png"), "Failed · corrupt.png");

        assert_eq!(q.inspector_card_title(), "Queued");
        assert_eq!(r.inspector_card_title(), "Compressing…");
        assert_eq!(f.inspector_card_title(), "Failed");
        assert_eq!(
            f.inspector_metrics_line("UI Smart", "Balanced"),
            "Failed: Corrupt CRC"
        );
    }

    #[test]
    fn batch_status_summary_always_reports_failures_and_skips() {
        assert_eq!(
            batch_status_summary(3, 0, 0, 1000, 400),
            "Processed 3 file(s) · saved 600 B (-60.0%) · 0 failed · 0 skipped"
        );
        assert_eq!(
            batch_status_summary(2, 1, 1, 1000, 500),
            "Processed 2 file(s) · saved 500 B (-50.0%) · 1 failed · 1 skipped"
        );
        assert_eq!(
            batch_status_summary(1, 0, 0, 100, 100),
            "Processed 1 file(s) · unchanged (0 B delta) · 0 failed · 0 skipped"
        );
        assert_eq!(
            batch_status_summary(1, 0, 0, 100, 250),
            "Processed 1 file(s) · larger by 150 B (2.5×) · 0 failed · 0 skipped"
        );
        assert_eq!(
            batch_status_summary(0, 2, 1, 0, 0),
            "Processed 0 file(s) · 2 failed · 1 skipped"
        );
    }
}

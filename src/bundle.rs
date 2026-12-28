//! Versioned self-contained JSON bundle (`cadre.json`) and shared panel-movement
//! derivation.
//!
//! One bundle format powers both the hosted GitHub Pages viewer (fetched from a
//! secret GitHub Gist's raw URL) and local offline HTML reports (inlined in a
//! `<script type="application/json" id="cadre-bundle">` tag). Local-only rerun
//! metadata is emitted separately with `data-local` so downloaded and shared
//! artifacts never leak machine paths or local state.

use crate::critique::{render, CritiqueInputs, CritiqueResult};
use crate::debate::{
    judged_line, AgentRef, ArgumentOut, CounterOut, JudgeOut, Outcome, Status, Verdict,
};
use crate::exit::{exit, USAGE};
use crate::icons;
use crate::limits::Length;
use crate::recipes::mock::Mock;
use crate::recipes::onepager::{
    ArtifactSection, Claim, Differing, OnePager, PanelNote, Stance as OnePagerStance,
};
use crate::recipes::{self, display_name, EmitOpts, Who};
use crate::store::{RunInputs, TurnRecord, SCHEMA_VERSION};
use crate::util::{html_escape, long_date, truncate};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const BUNDLE_VERSION: u32 = 1;
pub const VIEWER: &str = include_str!("../viewer/index.html");

// ---------------------------------------------------------------------------
// Panel movement (derived from opening + rebuttal turns; no extra LLM calls)
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MovementStep {
    pub round: u32,
    /// `"hold"`, `"revise"`, `"concede"`, or `"missed"`.
    pub stance: String,
    pub moved_by_raw: String,
    pub moved_by_labels: Vec<String>,
    pub moved_by_names: Vec<String>,
    pub confidence: Option<f64>,
    pub position: String,
    pub strongest_objection: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantMovement {
    pub label: String,
    pub agent: String,
    pub model: Option<String>,
    pub display_name: String,
    pub color_slot: usize,
    pub total_score: Option<f64>,
    pub failed: Option<String>,
    pub opening_position: String,
    pub opening_confidence: Option<f64>,
    pub final_position: String,
    pub steps: Vec<MovementStep>,
    /// `"hold"`, `"revise"`, `"concede"`, `"opened"` (0-round), or `"dropped"`.
    pub final_stance: String,
    pub moved_by_labels: Vec<String>,
    pub moved_by_names: Vec<String>,
    /// Concise one-line summary of what anchored or shifted this participant.
    pub summary_note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PanelCounts {
    pub agreed_arguments: usize,
    pub answered_counters: usize,
    pub open_counters: usize,
    pub held: usize,
    pub revised: usize,
    pub conceded: usize,
    pub dropped: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelMovement {
    pub participants: Vec<ParticipantMovement>,
    pub counts: PanelCounts,
}

fn plain_text(s: &str) -> String {
    s.replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn load_turn(run_dir: &Path, tag: &str, label: &str) -> Option<TurnRecord> {
    let p = run_dir.join("turns").join(format!("{tag}-{label}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

fn json_str(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn json_f64(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

fn json_str_list(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    x.as_str()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| x.to_string())
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Parses participant label references from a rebuttal's `moved_by` string
/// (e.g. `"B: claim"`, `"Participant B, C: ..."`, `"Participant B and C"`, `"B"`).
/// Returns `(matched_labels, optional_claim_text)`.
pub fn parse_moved_by(
    raw: &str,
    known_labels: &[String],
    self_label: &str,
) -> (Vec<String>, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "none" | "n/a" | "na" | "-" | "null"
        )
    {
        return (vec![], String::new());
    }

    let mut found: Vec<String> = Vec::new();
    let push_if_valid = |found: &mut Vec<String>, tok: &str| {
        let clean = tok
            .trim()
            .trim_matches(|c: char| {
                matches!(
                    c,
                    '[' | ']' | '(' | ')' | ',' | '.' | ';' | ':' | '"' | '\''
                )
            })
            .trim_end_matches("'s")
            .trim_end_matches("’s");
        let clean = clean
            .strip_prefix("Participant ")
            .or_else(|| clean.strip_prefix("participant "))
            .unwrap_or(clean)
            .trim();
        if !clean.is_empty()
            && clean != self_label
            && known_labels.iter().any(|l| l == clean)
            && !found.iter().any(|l| l == clean)
        {
            found.push(clean.to_string());
        }
    };

    // Case 1: Leading attribution before a colon, e.g. "B: ..." or "Participant B, C: ...".
    if let Some((head, tail)) = trimmed.split_once(':') {
        let head_words = head.split_whitespace().count();
        if head_words > 0 && head_words <= 8 {
            for part in head.split([',', '&', '/', '+']) {
                for sub in part.split_whitespace() {
                    if sub.eq_ignore_ascii_case("participant")
                        || sub.eq_ignore_ascii_case("participants")
                        || sub.eq_ignore_ascii_case("and")
                        || sub.eq_ignore_ascii_case("by")
                        || sub.eq_ignore_ascii_case("moved")
                    {
                        continue;
                    }
                    push_if_valid(&mut found, sub);
                }
            }
            if !found.is_empty() {
                return (found, plain_text(tail));
            }
        }
    }

    // Case 2: Whole string is a short list of labels, e.g. "B", "Participant B", "B, C", "B and C".
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.len() <= 6 {
        let mut all_label_list = true;
        let mut candidates = Vec::new();
        for part in trimmed.split([',', '&', '/', '+']) {
            for sub in part.split_whitespace() {
                let low = sub
                    .trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '.' | ';'))
                    .to_ascii_lowercase();
                if matches!(low.as_str(), "participant" | "participants" | "and" | "") {
                    continue;
                }
                let cleaned = sub
                    .trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '.' | ';'))
                    .trim_end_matches("'s")
                    .trim_end_matches("’s");
                if known_labels.iter().any(|l| l == cleaned) {
                    candidates.push(cleaned);
                } else {
                    all_label_list = false;
                }
            }
        }
        if all_label_list && !candidates.is_empty() {
            for c in candidates {
                push_if_valid(&mut found, c);
            }
            return (found, String::new());
        }
    }

    // Case 3: Scan free-form text for explicit "Participant X" or "[X]" mentions.
    for i in 0..words.len() {
        let w = words[i];
        let low = w
            .trim_matches(|c: char| !c.is_ascii_alphabetic())
            .to_ascii_lowercase();
        if (low == "participant" || low == "participants") && i + 1 < words.len() {
            push_if_valid(&mut found, words[i + 1]);
            // Also handle "Participants B and C" or "Participants B, C"
            let mut j = i + 2;
            while j < words.len() {
                let next = words[j];
                if (next.eq_ignore_ascii_case("and") || next == "&" || next == ",")
                    && j + 1 < words.len()
                {
                    push_if_valid(&mut found, words[j + 1]);
                    j += 2;
                    continue;
                }
                break;
            }
        } else if w.starts_with('[') && w.contains(']') {
            push_if_valid(&mut found, w);
        }
    }

    (found, plain_text(trimmed))
}

fn participant_order(v: &Verdict) -> Vec<(usize, Who)> {
    let mut who: Vec<Who> = v
        .participants
        .iter()
        .map(|p| Who {
            label: p.label.clone(),
            agent: p.agent.clone(),
            model: p.model.clone(),
            lead: false,
        })
        .collect();
    who.sort_by(|a, b| a.label.cmp(&b.label));
    who.into_iter()
        .enumerate()
        .map(|(i, w)| (i % 6 + 1, w))
        .collect()
}

/// Derives a structured panel-movement summary from a debate verdict and its
/// opening/rebuttal turn records (when available on disk).
pub fn derive_movement(run_dir: Option<&Path>, v: &Verdict) -> PanelMovement {
    let ordered = participant_order(v);
    let known_labels: Vec<String> = ordered.iter().map(|(_, w)| w.label.clone()).collect();
    let name_by_label: BTreeMap<String, String> = ordered
        .iter()
        .map(|(_, w)| (w.label.clone(), display_name(w)))
        .collect();
    let slot_by_label: BTreeMap<String, usize> = ordered
        .iter()
        .map(|(slot, w)| (w.label.clone(), *slot))
        .collect();
    let score_by_label: BTreeMap<String, f64> = v
        .scores
        .iter()
        .map(|s| (s.label.clone(), s.total))
        .collect();

    // Detect how many rebuttal rounds exist on disk (at least v.rounds_run).
    let mut max_round = v.rounds_run;
    if let Some(dir) = run_dir {
        let mut r = max_round + 1;
        while known_labels
            .iter()
            .any(|l| load_turn(dir, &format!("rebuttal.{r}"), l).is_some())
        {
            max_round = r;
            r += 1;
        }
    }

    let mut participants = Vec::new();
    let mut held = 0usize;
    let mut revised = 0usize;
    let mut conceded = 0usize;
    let mut dropped = 0usize;

    for p in &v.participants {
        let slot = slot_by_label.get(&p.label).copied().unwrap_or(1);
        let dname = name_by_label
            .get(&p.label)
            .cloned()
            .unwrap_or_else(|| p.agent.clone());
        let total_score = score_by_label.get(&p.label).copied();

        let opening_turn = run_dir.and_then(|d| load_turn(d, "opening", &p.label));
        let (opening_position, opening_confidence) = match opening_turn
            .as_ref()
            .and_then(|t| t.value.as_ref().filter(|_| t.status == "ok"))
        {
            Some(val) => (json_str(val, "position"), json_f64(val, "confidence")),
            None => (
                if v.rounds_run == 0 {
                    p.final_position.clone()
                } else {
                    String::new()
                },
                None,
            ),
        };

        let mut steps = Vec::new();
        if let Some(dir) = run_dir {
            for round in 1..=max_round {
                let tag = format!("rebuttal.{round}");
                if let Some(rec) = load_turn(dir, &tag, &p.label) {
                    if let Some(val) = rec.value.as_ref().filter(|_| rec.status == "ok") {
                        let stance = json_str(val, "stance").to_ascii_lowercase();
                        let stance = if stance.is_empty() {
                            "hold".to_string()
                        } else {
                            stance
                        };
                        let moved_raw = json_str(val, "moved_by");
                        let (m_labels, _) = parse_moved_by(&moved_raw, &known_labels, &p.label);
                        let m_names: Vec<String> = m_labels
                            .iter()
                            .map(|l| name_by_label.get(l).cloned().unwrap_or_else(|| l.clone()))
                            .collect();
                        steps.push(MovementStep {
                            round,
                            stance,
                            moved_by_raw: moved_raw,
                            moved_by_labels: m_labels,
                            moved_by_names: m_names,
                            confidence: json_f64(val, "confidence"),
                            position: json_str(val, "position"),
                            strongest_objection: json_str(val, "strongest_objection"),
                        });
                    } else if rec.status == "degraded" {
                        steps.push(MovementStep {
                            round,
                            stance: "hold".to_string(),
                            moved_by_raw: String::new(),
                            moved_by_labels: vec![],
                            moved_by_names: vec![],
                            confidence: None,
                            position: p.final_position.clone(),
                            strongest_objection: String::new(),
                        });
                    } else {
                        steps.push(MovementStep {
                            round,
                            stance: "missed".to_string(),
                            moved_by_raw: String::new(),
                            moved_by_labels: vec![],
                            moved_by_names: vec![],
                            confidence: None,
                            position: String::new(),
                            strongest_objection: String::new(),
                        });
                    }
                }
            }
        }

        let final_stance = if p.failed.is_some() {
            dropped += 1;
            "dropped".to_string()
        } else {
            let st = steps
                .iter()
                .rev()
                .find(|s| s.stance != "missed")
                .map(|s| s.stance.clone())
                .or_else(|| {
                    p.final_stance
                        .map(|s| format!("{s:?}").to_ascii_lowercase())
                })
                .unwrap_or_else(|| "opened".to_string());
            match st.as_str() {
                "hold" => held += 1,
                "revise" => revised += 1,
                "concede" => conceded += 1,
                _ => {}
            }
            st
        };

        let last_shift = steps.iter().rev().find(|s| {
            matches!(s.stance.as_str(), "revise" | "concede") || !s.moved_by_labels.is_empty()
        });

        let (moved_by_labels, moved_by_names, summary_note) = if p.failed.is_some() {
            (vec![], vec![], "dropped out".to_string())
        } else if matches!(final_stance.as_str(), "revise" | "concede") {
            if let Some(st) = last_shift {
                let (_, claim) = parse_moved_by(&st.moved_by_raw, &known_labels, &p.label);
                let note = if !st.moved_by_labels.is_empty() {
                    let who_list = st.moved_by_labels.join(", ");
                    if !claim.is_empty() && claim != st.moved_by_raw.trim() {
                        truncate(&format!("moved by {who_list}: {claim}"), 84)
                    } else {
                        format!("moved by {who_list}")
                    }
                } else if !st.moved_by_raw.trim().is_empty() {
                    truncate(&format!("moved by {}", plain_text(&st.moved_by_raw)), 84)
                } else {
                    truncate(&plain_text(&p.final_position), 76)
                };
                (st.moved_by_labels.clone(), st.moved_by_names.clone(), note)
            } else {
                (vec![], vec![], truncate(&plain_text(&p.final_position), 76))
            }
        } else {
            let pos = if !p.final_position.trim().is_empty() {
                plain_text(&p.final_position)
            } else {
                plain_text(&opening_position)
            };
            (vec![], vec![], truncate(&pos, 76))
        };

        participants.push(ParticipantMovement {
            label: p.label.clone(),
            agent: p.agent.clone(),
            model: p.model.clone(),
            display_name: dname,
            color_slot: slot,
            total_score,
            failed: p.failed.clone(),
            opening_position,
            opening_confidence,
            final_position: p.final_position.clone(),
            steps,
            final_stance,
            moved_by_labels,
            moved_by_names,
            summary_note,
        });
    }

    // Alive participants sorted by score descending (tie-break by label), dropped last.
    participants.sort_by(|a, b| {
        a.failed
            .is_some()
            .cmp(&b.failed.is_some())
            .then_with(|| {
                b.total_score
                    .unwrap_or(-1.0)
                    .partial_cmp(&a.total_score.unwrap_or(-1.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.label.cmp(&b.label))
    });

    let answered_counters = v
        .counterarguments
        .iter()
        .filter(|c| c.status == Status::Answered)
        .count();
    let open_counters = v
        .counterarguments
        .iter()
        .filter(|c| c.status == Status::Open)
        .count();

    PanelMovement {
        participants,
        counts: PanelCounts {
            agreed_arguments: v.arguments.len(),
            answered_counters,
            open_counters,
            held,
            revised,
            conceded,
            dropped,
        },
    }
}

// ---------------------------------------------------------------------------
// Versioned bundle (`cadre.json`) types
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BundleParticipant {
    pub label: String,
    pub agent: String,
    pub model: Option<String>,
    pub display_name: String,
    pub color_slot: usize,
    pub icon_kind: String, // "mark" | "bot"
    pub lead: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DebateVerdict {
    pub question: String,
    pub question_summary: String,
    pub outcome: Outcome,
    pub winner: Option<AgentRef>,
    pub decision: String,
    pub detail: String,
    pub arguments: Vec<ArgumentOut>,
    pub counterarguments: Vec<CounterOut>,
    pub conceded: Vec<String>,
    pub scores: Vec<crate::debate::ScoreOut>,
    pub judge: JudgeOut,
    pub judged_line: String,
    pub rounds_run: u32,
    pub length: Length,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DebateTurn {
    pub label: String,
    pub agent: String,
    pub display_name: String,
    pub model: Option<String>,
    pub color_slot: usize,
    pub status: String,
    pub duration_ms: u64,
    pub repaired: bool,
    pub trimmed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub position: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub strongest_objection: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub response: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stance: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub moved_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DebateRound {
    pub id: String,
    pub kind: String, // "opening" | "rebuttal"
    pub round: u32,
    pub title: String,
    pub intro: String,
    pub turns: Vec<DebateTurn>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BallotScore {
    pub participant: String,
    pub evidence: f64,
    pub logic: f64,
    pub objection: f64,
    pub practicality: f64,
    pub total: f64,
    pub reason: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JudgeBallot {
    pub label: String,
    pub agent: String,
    pub display_name: String,
    pub model: Option<String>,
    pub color_slot: usize,
    pub status: String,
    pub duration_ms: u64,
    pub repaired: bool,
    pub trimmed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outcome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub winner: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub decision: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scores: Vec<BallotScore>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arguments: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counterarguments: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conceded: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DebateBundle {
    pub verdict: DebateVerdict,
    pub movement: PanelMovement,
    pub rounds: Vec<DebateRound>,
    pub ballots: Vec<JudgeBallot>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedPerspective {
    pub by: String,
    pub gist: String,
    pub lean: String, // "for" | "against" | "mixed"
    pub claims: Vec<Claim>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedReason {
    pub point: String,
    pub perspectives: Vec<NormalizedPerspective>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedOnePager {
    /// `"decision"` or `"artifact"`.
    #[serde(default = "default_onepager_mode")]
    pub mode: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<NormalizedReason>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub headline: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subhead: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<ArtifactSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<PanelNote>,
    #[serde(default)]
    pub differing: Vec<Differing>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next_step: String,
}

fn default_onepager_mode() -> String {
    "decision".into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OnePagerBundle {
    pub content: NormalizedOnePager,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MockBundle {
    pub content: Mock,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub bundle_version: u32,
    pub schema_version: u32,
    pub kind: String, // "debate" | "critique" | "onepager" | "mock" | "doc" | "files"
    pub run: String,
    pub title: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when_short: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gist_url: Option<String>,
    pub markdown: String,
    pub participants: Vec<BundleParticipant>,
    pub icons: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remaining_failures: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debate: Option<DebateBundle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critique: Option<render::Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onepager: Option<OnePagerBundle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock: Option<MockBundle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<FilesBundle>,
    /// How a collab artifact was made: provenance, ranking, overruled views,
    /// edits and fix rounds. Absent for debates and older runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<recipes::Process>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FilesBundle {
    pub content: recipes::files::FileSet,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
}

fn process_of(opts: &EmitOpts) -> Option<recipes::Process> {
    (!opts.process.is_empty() || opts.process.rounds.as_ref().is_some_and(|r| r.used > 0))
        .then(|| opts.process.clone())
}

/// Local-only rerun configuration emitted inside `<script id="cadre-local" data-local>`
/// for local HTML files, and never included in `cadre.json` or shared/downloaded copies.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LocalData {
    Debate {
        run: String,
        agents: Vec<String>,
        rounds: u32,
        judge: String,
        grounded: bool,
        length: Length,
        context: usize,
    },
    Critique {
        run: String,
        agents: Vec<String>,
        lead: String,
        rounds: u32,
        grounded: bool,
        length: Length,
    },
    Collab {
        run: String,
        agents: Vec<String>,
        lead: String,
        grounded: bool,
    },
}

fn collect_icon(icons_map: &mut BTreeMap<String, String>, display_name: &str) -> String {
    let (svg, kind) = icons::raw_icon(display_name);
    icons_map
        .entry(display_name.to_string())
        .or_insert_with(|| svg.to_string());
    kind.to_string()
}

fn read_run_inputs(run_dir: &Path) -> Option<RunInputs> {
    let text = std::fs::read_to_string(run_dir.join("run.json")).ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
    serde_json::from_value(val["inputs"].clone()).ok()
}

fn read_run_brief(run_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(run_dir.join("run.json")).ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
    val["inputs"]["brief"]
        .as_str()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(String::from)
}

pub fn local_data_for_debate(run_dir: &Path, run_id: &str) -> Option<LocalData> {
    match read_run_inputs(run_dir)? {
        RunInputs::Debate(i) => Some(LocalData::Debate {
            run: run_id.to_string(),
            agents: i.agents,
            rounds: i.rounds,
            judge: i.judge,
            grounded: i.grounded,
            length: i.length,
            context: i.context.len(),
        }),
        _ => None,
    }
}

pub fn local_data_for_collab(opts: &EmitOpts) -> Option<LocalData> {
    let dir = opts.run_dir.as_deref()?;
    match read_run_inputs(dir)? {
        RunInputs::Collab(i) => Some(LocalData::Collab {
            run: opts.run.clone(),
            agents: i.agents,
            lead: i.lead,
            grounded: i.grounded,
        }),
        _ => None,
    }
}

fn make_debate_turn(
    label: &str,
    rec: &TurnRecord,
    participants: &[BundleParticipant],
    icons_map: &mut BTreeMap<String, String>,
    is_rebuttal: bool,
) -> DebateTurn {
    let found = participants.iter().find(|p| p.label == label);
    let (slot, dname, default_model) = match found {
        Some(p) => (p.color_slot, p.display_name.clone(), p.model.clone()),
        None => {
            let w = Who {
                label: label.to_string(),
                agent: rec.agent.clone(),
                model: rec.model.clone(),
                lead: false,
            };
            let dn = display_name(&w);
            collect_icon(icons_map, &dn);
            (0, dn, rec.model.clone())
        }
    };
    let model = rec.model.clone().or(default_model);
    if let Some(val) = rec.value.as_ref().filter(|_| rec.status == "ok") {
        DebateTurn {
            label: label.to_string(),
            agent: rec.agent.clone(),
            display_name: dname,
            model,
            color_slot: slot,
            status: rec.status.clone(),
            duration_ms: rec.duration_ms,
            repaired: rec.repaired,
            trimmed: rec.trimmed,
            position: json_str(val, "position"),
            claims: json_str_list(val, "claims"),
            confidence: json_f64(val, "confidence"),
            strongest_objection: if is_rebuttal {
                json_str(val, "strongest_objection")
            } else {
                String::new()
            },
            response: if is_rebuttal {
                json_str(val, "response")
            } else {
                String::new()
            },
            stance: if is_rebuttal {
                json_str(val, "stance")
            } else {
                String::new()
            },
            moved_by: if is_rebuttal {
                json_str(val, "moved_by")
            } else {
                String::new()
            },
            error: None,
            raw: None,
        }
    } else {
        let error = rec
            .error
            .as_ref()
            .map(|e| format!("{:?}: {}", e.class, truncate(&e.message, 800)))
            .or_else(|| Some("no answer".into()));
        let raw = rec
            .raw
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(|r| truncate(r, 6000));
        DebateTurn {
            label: label.to_string(),
            agent: rec.agent.clone(),
            display_name: dname,
            model,
            color_slot: slot,
            status: rec.status.clone(),
            duration_ms: rec.duration_ms,
            repaired: rec.repaired,
            trimmed: rec.trimmed,
            position: String::new(),
            claims: vec![],
            confidence: None,
            strongest_objection: String::new(),
            response: String::new(),
            stance: String::new(),
            moved_by: String::new(),
            error,
            raw,
        }
    }
}

fn make_ballot(
    label: &str,
    rec: &TurnRecord,
    participants: &[BundleParticipant],
    icons_map: &mut BTreeMap<String, String>,
) -> JudgeBallot {
    let found = participants.iter().find(|p| p.label == label);
    let (slot, dname, default_model) = match found {
        Some(p) => (p.color_slot, p.display_name.clone(), p.model.clone()),
        None => {
            let w = Who {
                label: label.to_string(),
                agent: rec.agent.clone(),
                model: rec.model.clone(),
                lead: false,
            };
            let dn = display_name(&w);
            collect_icon(icons_map, &dn);
            (0, dn, rec.model.clone())
        }
    };
    let model = rec.model.clone().or(default_model);
    if let Some(val) = rec.value.as_ref().filter(|_| rec.status == "ok") {
        let scores: Vec<BallotScore> = val
            .get("scores")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|sc| json_str(sc, "participant") != label)
            .map(|sc| {
                let f = |k: &str| sc.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let (e, l, o, p) = (f("evidence"), f("logic"), f("objection"), f("practicality"));
                BallotScore {
                    participant: json_str(sc, "participant"),
                    evidence: e,
                    logic: l,
                    objection: o,
                    practicality: p,
                    total: ((e + l + o + p) * 100.0).round() / 100.0,
                    reason: json_str(sc, "reason"),
                }
            })
            .collect();
        let points = |k: &str| -> Vec<String> {
            val.get(k)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|x| {
                    let r = json_str(x, "response");
                    if r.is_empty() {
                        json_str(x, "point")
                    } else {
                        format!("{} — {}: {r}", json_str(x, "point"), json_str(x, "status"))
                    }
                })
                .filter(|p| !p.is_empty())
                .collect()
        };
        JudgeBallot {
            label: label.to_string(),
            agent: rec.agent.clone(),
            display_name: dname,
            model,
            color_slot: slot,
            status: rec.status.clone(),
            duration_ms: rec.duration_ms,
            repaired: rec.repaired,
            trimmed: rec.trimmed,
            outcome: json_str(val, "outcome"),
            winner: json_str(val, "winner"),
            decision: json_str(val, "decision"),
            detail: json_str(val, "detail"),
            scores,
            arguments: points("arguments"),
            counterarguments: points("counterarguments"),
            conceded: json_str_list(val, "conceded"),
            error: None,
            raw: None,
        }
    } else {
        let error = rec
            .error
            .as_ref()
            .map(|e| format!("{:?}: {}", e.class, truncate(&e.message, 800)))
            .or_else(|| Some("no answer".into()));
        let raw = rec
            .raw
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(|r| truncate(r, 6000));
        JudgeBallot {
            label: label.to_string(),
            agent: rec.agent.clone(),
            display_name: dname,
            model,
            color_slot: slot,
            status: rec.status.clone(),
            duration_ms: rec.duration_ms,
            repaired: rec.repaired,
            trimmed: rec.trimmed,
            outcome: String::new(),
            winner: String::new(),
            decision: String::new(),
            detail: String::new(),
            scores: vec![],
            arguments: vec![],
            counterarguments: vec![],
            conceded: vec![],
            error,
            raw,
        }
    }
}

impl Bundle {
    pub fn from_critique(
        r: &CritiqueResult,
        inp: &CritiqueInputs,
        dir: &Path,
        length: Length,
        for_share: bool,
    ) -> Bundle {
        let mut icons = BTreeMap::new();
        let scrub = render::scrubber(r, inp);
        let participants = r
            .participants
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut who = Who {
                    label: p.label.clone(),
                    agent: p.agent.clone(),
                    model: p.model.clone(),
                    lead: p.agent == r.lead,
                };
                scrub(&mut who.agent);
                if let Some(model) = &mut who.model {
                    scrub(model);
                }
                let name = display_name(&who);
                BundleParticipant {
                    label: who.label,
                    agent: who.agent,
                    model: who.model,
                    lead: who.lead,
                    icon_kind: collect_icon(&mut icons, &name),
                    color_slot: i % 6 + 1,
                    display_name: name,
                    failed: p.failed.as_ref().map(|_| "review unavailable".to_string()),
                }
            })
            .collect();
        let when = crate::report::run_when(dir);
        let local_dir = (!for_share).then_some(dir);
        let title = render::title(r);
        let (page, remaining_failures) = render::Page::public(r, inp, length);
        Bundle {
            bundle_version: BUNDLE_VERSION,
            schema_version: SCHEMA_VERSION,
            kind: "critique".into(),
            run: r.run.clone(),
            created: when.as_ref().map(|w| w.iso.clone()).unwrap_or_default(),
            date: when.as_ref().map(|w| w.long.clone()).unwrap_or_default(),
            when_short: when.map(|w| w.short).unwrap_or_default(),
            elapsed_secs: None,
            share_url: crate::share::link(local_dir),
            gist_url: crate::share::gist_link(local_dir),
            file: crate::share::slug(&title, &r.run),
            markdown: page.text(&title, &remaining_failures, true),
            title,
            participants,
            icons,
            remaining_failures,
            critique: Some(page),
            debate: None,
            onepager: None,
            mock: None,
            files: None,
            process: None,
        }
    }

    pub fn from_debate(
        run_dir: &Path,
        v: &Verdict,
        elapsed_secs: Option<u64>,
        for_share: bool,
    ) -> Bundle {
        let mut icons_map = BTreeMap::new();
        let ordered = participant_order(v);
        let participants: Vec<BundleParticipant> = ordered
            .iter()
            .map(|(slot, w)| {
                let dname = display_name(w);
                let icon_kind = collect_icon(&mut icons_map, &dname);
                let failed = v
                    .participants
                    .iter()
                    .find(|p| p.label == w.label)
                    .and_then(|p| p.failed.clone());
                BundleParticipant {
                    label: w.label.clone(),
                    agent: w.agent.clone(),
                    model: w.model.clone(),
                    display_name: dname,
                    color_slot: *slot,
                    icon_kind,
                    lead: false,
                    failed,
                }
            })
            .collect();
        if v.judge.mode != "panel" {
            let jw = Who {
                label: String::new(),
                agent: v.judge.agent.clone(),
                model: v.judge.model.clone(),
                lead: false,
            };
            collect_icon(&mut icons_map, &display_name(&jw));
        }

        let labels: Vec<String> = participants.iter().map(|p| p.label.clone()).collect();
        let mut rounds = Vec::new();
        let opening_turns: Vec<DebateTurn> = labels
            .iter()
            .filter_map(|l| {
                load_turn(run_dir, "opening", l)
                    .map(|r| make_debate_turn(l, &r, &participants, &mut icons_map, false))
            })
            .collect();
        if !opening_turns.is_empty() {
            rounds.push(DebateRound {
                id: "opening".into(),
                kind: "opening".into(),
                round: 0,
                title: "Opening".into(),
                intro: "Each agent answered on its own, before seeing anyone else.".into(),
                turns: opening_turns,
            });
        }
        let mut round = 1u32;
        loop {
            let tag = format!("rebuttal.{round}");
            let turns: Vec<DebateTurn> = labels
                .iter()
                .filter_map(|l| {
                    load_turn(run_dir, &tag, l)
                        .map(|r| make_debate_turn(l, &r, &participants, &mut icons_map, true))
                })
                .collect();
            if turns.is_empty() {
                break;
            }
            rounds.push(DebateRound {
                id: format!("round-{round}"),
                kind: "rebuttal".into(),
                round,
                title: format!("Rebuttal round {round}"),
                intro: "Each agent saw the others' current positions by letter only, answered the strongest point against its own, and held, revised or conceded.".into(),
                turns,
            });
            round += 1;
        }

        let mut ballots: Vec<JudgeBallot> = labels
            .iter()
            .filter_map(|l| {
                load_turn(run_dir, "panel", l)
                    .map(|r| make_ballot(l, &r, &participants, &mut icons_map))
            })
            .collect();
        for i in 1..=8 {
            let l = format!("J{i}");
            if let Some(r) = load_turn(run_dir, "judge", &l) {
                ballots.push(make_ballot(&l, &r, &participants, &mut icons_map));
            }
        }

        let title = crate::report::title(v);
        let when = crate::report::run_when(run_dir);
        let created = when.as_ref().map(|w| w.iso.clone()).unwrap_or_default();
        let date = when
            .as_ref()
            .map(|w| w.long.clone())
            .unwrap_or_else(long_date);
        let when_short = when.as_ref().map(|w| w.short.clone()).unwrap_or_default();
        let (share_url, gist_url) = if for_share {
            (None, None)
        } else {
            (
                crate::share::link(Some(run_dir)),
                crate::share::gist_link(Some(run_dir)),
            )
        };
        let mut jline = judged_line(v);
        if v.judge.mode == "panel" {
            jline.push_str("; each score is the average of the others' scores");
        }
        jline.push('.');
        let movement = derive_movement(Some(run_dir), v);
        let md = crate::report::markdown(Some(run_dir), v);

        Bundle {
            bundle_version: BUNDLE_VERSION,
            schema_version: SCHEMA_VERSION,
            kind: "debate".into(),
            run: v.run.clone(),
            title: title.clone(),
            file: crate::share::slug(&title, &v.run),
            created,
            date,
            when_short,
            elapsed_secs,
            share_url,
            gist_url,
            markdown: md,
            participants,
            icons: icons_map,
            remaining_failures: vec![],
            debate: Some(DebateBundle {
                verdict: DebateVerdict {
                    question: v.question.clone(),
                    question_summary: v.question_summary.clone(),
                    outcome: v.outcome,
                    winner: v.winner.clone(),
                    decision: v.decision.clone(),
                    detail: v.detail.clone(),
                    arguments: v.arguments.clone(),
                    counterarguments: v.counterarguments.clone(),
                    conceded: v.conceded.clone(),
                    scores: v.scores.clone(),
                    judge: v.judge.clone(),
                    judged_line: jline,
                    rounds_run: v.rounds_run,
                    length: v.length,
                },
                movement,
                rounds,
                ballots,
            }),
            onepager: None,
            critique: None,
            mock: None,
            files: None,
            process: None,
        }
    }

    pub fn from_onepager(p: &OnePager, opts: &EmitOpts, for_share: bool) -> Bundle {
        let mut icons_map = BTreeMap::new();
        let participants: Vec<BundleParticipant> = opts
            .participants
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let dname = display_name(w);
                let icon_kind = collect_icon(&mut icons_map, &dname);
                BundleParticipant {
                    label: w.label.clone(),
                    agent: w.agent.clone(),
                    model: w.model.clone(),
                    display_name: dname,
                    color_slot: i % 6 + 1,
                    icon_kind,
                    lead: w.lead,
                    failed: None,
                }
            })
            .collect();

        let normalized = match p {
            OnePager::Decision(d) => NormalizedOnePager {
                mode: "decision".into(),
                title: d.title.trim().to_string(),
                question: d.question.trim().to_string(),
                answer: d.answer.trim().to_string(),
                reasons: d
                    .reasons
                    .iter()
                    .map(|r| {
                        let mut views = r.views();
                        views.sort_by_key(|v| {
                            opts.participants
                                .iter()
                                .position(|w| w.label == v.by.trim())
                                .unwrap_or(usize::MAX)
                        });
                        NormalizedReason {
                            point: r.point.trim().to_string(),
                            perspectives: views
                                .into_iter()
                                .map(|v| {
                                    let pro = v
                                        .claims
                                        .iter()
                                        .any(|c| c.stance == OnePagerStance::Supports);
                                    let con = v
                                        .claims
                                        .iter()
                                        .any(|c| c.stance == OnePagerStance::Dissents);
                                    let lean = match (pro, con) {
                                        (true, true) => "mixed",
                                        (false, true) => "against",
                                        _ => "for",
                                    }
                                    .to_string();
                                    NormalizedPerspective {
                                        by: v.by,
                                        gist: v.gist,
                                        lean,
                                        claims: v.claims,
                                    }
                                })
                                .collect(),
                        }
                    })
                    .collect(),
                headline: String::new(),
                subhead: String::new(),
                sections: vec![],
                notes: vec![],
                differing: d.differing.clone(),
                next_step: d.next_step.trim().to_string(),
            },
            OnePager::Artifact(a) => NormalizedOnePager {
                mode: "artifact".into(),
                title: a.title.trim().to_string(),
                question: String::new(),
                answer: String::new(),
                reasons: vec![],
                headline: a.headline.trim().to_string(),
                subhead: a.subhead.trim().to_string(),
                sections: a.sections.clone(),
                notes: a.notes.clone(),
                differing: a.differing.clone(),
                next_step: String::new(),
            },
        };

        let when = opts.run_dir.as_deref().and_then(crate::report::run_when);
        let created = when.as_ref().map(|w| w.iso.clone()).unwrap_or_default();
        let date = if !opts.date.is_empty() {
            opts.date.clone()
        } else {
            when.as_ref()
                .map(|w| w.long.clone())
                .unwrap_or_else(long_date)
        };
        let when_short = when.as_ref().map(|w| w.short.clone()).unwrap_or_default();
        let (share_url, gist_url) = if for_share {
            (None, None)
        } else {
            (
                opts.link(),
                crate::share::gist_link(opts.run_dir.as_deref()),
            )
        };
        let brief = opts.run_dir.as_deref().and_then(read_run_brief);
        let title = p.title().trim().to_string();
        let md = recipes::onepager::markdown_for(p, opts);

        Bundle {
            bundle_version: BUNDLE_VERSION,
            schema_version: SCHEMA_VERSION,
            kind: "onepager".into(),
            run: opts.run.clone(),
            title: title.clone(),
            file: crate::share::slug(&title, &opts.run),
            created,
            date,
            when_short,
            elapsed_secs: opts.elapsed_secs,
            share_url,
            gist_url,
            markdown: md,
            participants,
            icons: icons_map,
            remaining_failures: opts.remaining_failures.clone(),
            debate: None,
            onepager: Some(OnePagerBundle {
                content: normalized,
                brief,
            }),
            critique: None,
            mock: None,
            files: None,
            process: process_of(opts),
        }
    }

    pub fn from_mock(m: &Mock, opts: &EmitOpts, for_share: bool) -> Bundle {
        let mut icons_map = BTreeMap::new();
        let participants: Vec<BundleParticipant> = opts
            .participants
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let dname = display_name(w);
                let icon_kind = collect_icon(&mut icons_map, &dname);
                BundleParticipant {
                    label: w.label.clone(),
                    agent: w.agent.clone(),
                    model: w.model.clone(),
                    display_name: dname,
                    color_slot: i % 6 + 1,
                    icon_kind,
                    lead: w.lead,
                    failed: None,
                }
            })
            .collect();

        let when = opts.run_dir.as_deref().and_then(crate::report::run_when);
        let created = when.as_ref().map(|w| w.iso.clone()).unwrap_or_default();
        let date = if !opts.date.is_empty() {
            opts.date.clone()
        } else {
            when.as_ref()
                .map(|w| w.long.clone())
                .unwrap_or_else(long_date)
        };
        let when_short = when.as_ref().map(|w| w.short.clone()).unwrap_or_default();
        let (share_url, gist_url) = if for_share {
            (None, None)
        } else {
            (
                opts.link(),
                crate::share::gist_link(opts.run_dir.as_deref()),
            )
        };
        let brief = opts.run_dir.as_deref().and_then(read_run_brief);
        let title = m.title.trim().to_string();
        let md = recipes::mock::markdown(m, opts);

        Bundle {
            bundle_version: BUNDLE_VERSION,
            schema_version: SCHEMA_VERSION,
            kind: "mock".into(),
            run: opts.run.clone(),
            title: title.clone(),
            file: crate::share::slug(&title, &opts.run),
            created,
            date,
            when_short,
            elapsed_secs: opts.elapsed_secs,
            share_url,
            gist_url,
            markdown: md,
            participants,
            icons: icons_map,
            remaining_failures: opts.remaining_failures.clone(),
            debate: None,
            onepager: None,
            critique: None,
            mock: Some(MockBundle {
                content: m.clone(),
                brief,
            }),
            files: None,
            process: process_of(opts),
        }
    }

    /// A document (doc or a user recipe): the one-pager's artifact page under
    /// its own kind, with the document's Markdown.
    pub fn from_doc(
        d: &recipes::onepager::ArtifactOnePager,
        opts: &EmitOpts,
        for_share: bool,
    ) -> Bundle {
        let mut b = Bundle::from_onepager(&OnePager::Artifact(d.clone()), opts, for_share);
        b.kind = "doc".into();
        b.markdown = recipes::doc::markdown(d, opts);
        b
    }

    /// A set of files: each with its path, contents and who wrote it.
    pub fn from_files(f: &recipes::files::FileSet, opts: &EmitOpts, for_share: bool) -> Bundle {
        let mut b = Bundle::from_onepager(
            &OnePager::Artifact(recipes::onepager::ArtifactOnePager {
                title: f.title.clone(),
                headline: String::new(),
                subhead: String::new(),
                sections: vec![],
                notes: vec![],
                differing: vec![],
                source: String::new(),
                text: String::new(),
            }),
            opts,
            for_share,
        );
        b.kind = "files".into();
        b.onepager = None;
        b.markdown = recipes::files::markdown(f, opts);
        b.files = Some(FilesBundle {
            content: f.clone(),
            brief: opts.run_dir.as_deref().and_then(read_run_brief),
        });
        b
    }

    pub fn from_run_dir(dir: &Path, for_share: bool) -> Result<Bundle> {
        let text = std::fs::read_to_string(dir.join("result.json")).map_err(|_| {
            exit(
                USAGE,
                format!(
                    "run {} has no result yet; `cadre resume` finishes it",
                    dir.display()
                ),
            )
        })?;
        let result: Value = serde_json::from_str(&text)
            .with_context(|| format!("parsing {}", dir.join("result.json").display()))?;
        if result["kind"] == "critique" {
            let Some(RunInputs::Critique(inp)) = read_run_inputs(dir) else {
                return Err(exit(USAGE, "cannot read the critique inputs in run.json"));
            };
            let r: CritiqueResult = serde_json::from_value(result)?;
            return Ok(Bundle::from_critique(&r, &inp, dir, inp.length, for_share));
        }
        if result["kind"] == "debate" {
            let v: Verdict = serde_json::from_value(result).map_err(|e| {
                exit(
                    USAGE,
                    format!("run {} was made by an older cadre: {e}", dir.display()),
                )
            })?;
            return Ok(Bundle::from_debate(dir, &v, None, for_share));
        }
        let name = result["recipe"].as_str().unwrap_or("");
        let content_path = dir.join("out").join("content.json");
        let content_text = std::fs::read_to_string(&content_path)
            .with_context(|| format!("reading {}", content_path.display()))?;
        let content: Value = serde_json::from_str(&content_text)?;
        let opts = EmitOpts::for_run(dir, &result, crate::config::Format::Html, None);
        match name {
            "onepager" | "spike" => {
                let p: OnePager = serde_json::from_value(content)?;
                Ok(Bundle::from_onepager(&p, &opts, for_share))
            }
            "mock" => {
                let m: Mock = serde_json::from_value(content)?;
                Ok(Bundle::from_mock(&m, &opts, for_share))
            }
            "files" => {
                let f: recipes::files::FileSet = serde_json::from_value(content)?;
                Ok(Bundle::from_files(&f, &opts, for_share))
            }
            "epic" => Err(exit(
                USAGE,
                format!("{name} runs have no page to share; `cadre apply` files an epic"),
            )),
            _ => {
                let d: recipes::onepager::ArtifactOnePager = serde_json::from_value(content)?;
                Ok(Bundle::from_doc(&d, &opts, for_share))
            }
        }
    }

    #[allow(dead_code)]
    pub fn for_local(dir: &Path) -> Result<Bundle> {
        Self::from_run_dir(dir, false)
    }

    pub fn for_share(dir: &Path) -> Result<Bundle> {
        Self::from_run_dir(dir, true)
    }
}

/// Safe JSON serialization for embedding inside a `<script type="application/json">` element.
pub fn script_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".into())
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Renders a self-contained offline HTML page by embedding `bundle` (and optional
/// `data-local` rerun settings) into the built-in unified viewer.
pub fn render_viewer(bundle: &Bundle, local: Option<&LocalData>) -> String {
    render_html(VIEWER, bundle, local)
}

/// Renders a self-contained offline HTML page by embedding `bundle` (and optional
/// `data-local` rerun settings) into the unified viewer template.
pub fn render_html(viewer_template: &str, bundle: &Bundle, local: Option<&LocalData>) -> String {
    let mut footer_parts = vec![bundle.title.clone()];
    if !bundle.run.is_empty() {
        footer_parts.push(format!("cadre run {}", bundle.run));
    }
    if !bundle.date.is_empty() {
        footer_parts.push(bundle.date.clone());
    }
    let print_head =
        crate::share::print_head(&bundle.title, &bundle.run, &footer_parts.join(" · "));
    let mut payload = format!(
        "<script type=\"application/json\" id=\"cadre-bundle\">{}</script>",
        script_json(bundle)
    );
    if let Some(loc) = local {
        payload.push_str(&format!(
            "\n<script type=\"application/json\" id=\"cadre-local\" data-local>{}</script>",
            script_json(loc)
        ));
    }
    viewer_template
        .replace(
            "<title>Cadre Viewer</title>",
            &format!("<title>{}</title>", html_escape(&bundle.title)),
        )
        .replace("<!--CADRE_PRINT-->", &print_head)
        .replace("<!--CADRE_BUNDLE-->", &payload)
}

/// JSON Schema for `cadre schema bundle`.
pub fn schema() -> Value {
    let str_ = json!({"type": "string"});
    let nullable_str = json!({"type": ["string", "null"]});
    let strs = json!({"type": "array", "items": {"type": "string"}});
    let participant = json!({
        "type": "object",
        "required": ["label", "agent", "displayName", "colorSlot", "iconKind", "lead"],
        "properties": {
            "label": str_,
            "agent": str_,
            "model": nullable_str,
            "displayName": str_,
            "colorSlot": {"type": "integer", "minimum": 1, "maximum": 6},
            "iconKind": {"enum": ["mark", "bot"]},
            "lead": {"type": "boolean"},
            "failed": nullable_str
        }
    });
    let movement_step = json!({
        "type": "object",
        "required": ["round", "stance", "movedByRaw", "movedByLabels", "movedByNames", "position", "strongestObjection"],
        "properties": {
            "round": {"type": "integer", "minimum": 1},
            "stance": {"enum": ["hold", "revise", "concede", "missed"]},
            "movedByRaw": str_,
            "movedByLabels": strs,
            "movedByNames": strs,
            "confidence": {"type": ["number", "null"]},
            "position": str_,
            "strongestObjection": str_
        }
    });
    let participant_movement = json!({
        "type": "object",
        "required": ["label", "agent", "displayName", "colorSlot", "openingPosition", "finalPosition", "steps", "finalStance", "movedByLabels", "movedByNames", "summaryNote"],
        "properties": {
            "label": str_,
            "agent": str_,
            "model": nullable_str,
            "displayName": str_,
            "colorSlot": {"type": "integer", "minimum": 1, "maximum": 6},
            "totalScore": {"type": ["number", "null"]},
            "failed": nullable_str,
            "openingPosition": str_,
            "openingConfidence": {"type": ["number", "null"]},
            "finalPosition": str_,
            "steps": {"type": "array", "items": movement_step},
            "finalStance": {"enum": ["hold", "revise", "concede", "opened", "dropped"]},
            "movedByLabels": strs,
            "movedByNames": strs,
            "summaryNote": str_
        }
    });
    let counts_schema = json!({
        "type": "object",
        "properties": {
            "agreedArguments": {"type": "integer"},
            "answeredCounters": {"type": "integer"},
            "openCounters": {"type": "integer"},
            "held": {"type": "integer"},
            "revised": {"type": "integer"},
            "conceded": {"type": "integer"},
            "dropped": {"type": "integer"}
        }
    });
    let movement_schema = json!({
        "type": "object",
        "required": ["participants", "counts"],
        "properties": {
            "participants": {"type": "array", "items": participant_movement},
            "counts": counts_schema
        }
    });
    let count = json!({"type": "integer", "minimum": 0});
    let issue = json!({
        "type": "object",
        "required": ["id","headline","severity","confidence","support","disputed","earlier",
                     "refinements","impact","dissent","evidence","findings","actions"],
        "properties": {
            "id": str_, "headline": str_, "severity": str_, "confidence": str_,
            "support": count, "disputed": count, "earlier": count, "refinements": count,
            "impact": str_, "dissent": str_, "evidence": str_, "findings": strs,
            "actions": {"type":"array","items":{
                "type":"object","required":["takeaway","change","verify"],
                "properties":{"takeaway":str_,"change":str_,"verify":str_}
            }}
        }
    });
    let critique_sections = json!({
        "type": "array",
        "items": {
            "type": "object", "required": ["title", "numbered", "items"],
            "properties": {
                "title": str_, "numbered": {"type": "boolean"},
                "items": {"type": "array", "items": {
                    "type": "object", "required": ["text"],
                    "properties": {"text": str_, "reference": str_, "notes": strs, "issue": issue}
                }}
            }
        }
    });
    let debate_schema = json!({
        "type": ["object", "null"],
        "properties": {
            "verdict": {"type": "object"},
            "movement": movement_schema,
            "rounds": {"type": "array", "items": {"type": "object"}},
            "ballots": {"type": "array", "items": {"type": "object"}}
        }
    });
    let edit_item = json!({"type": "object", "properties": {"id": str_, "by": str_, "file": str_, "why": str_, "status": {"enum": ["applied", "rejected", "conflict", "failed"]}, "reason": str_}});
    let process_schema = json!({
        "type": ["object", "null"],
        "description": "How a collab artifact was made; participant letters refer to participants[].label. Kind doc reuses the onepager payload (artifact mode).",
        "properties": {
            "provenance": {"type": "array", "items": {"type": "object", "properties": {"element": str_, "by": strs}}},
            "standings": {"type": "array", "items": {"type": "object", "properties": {"label": str_, "score": {"type": "integer"}, "rank": {"type": "integer"}, "fused": {"type": "boolean"}}}},
            "overruled": {"type": "array", "items": {"type": "object", "properties": {"view": str_, "by": strs, "why": str_}}},
            "edits": {"type": "array", "items": edit_item},
            "rounds": {"type": ["object", "null"], "properties": {"used": {"type": "integer"}, "max": {"type": "integer"}, "stop": str_}},
            "parent": nullable_str,
            "feedback": nullable_str
        }
    });
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "cadre viewer bundle (cadre.json)",
        "type": "object",
        "required": ["bundleVersion", "schemaVersion", "kind", "run", "title", "file", "markdown", "participants", "icons"],
        "properties": {
            "bundleVersion": {"const": BUNDLE_VERSION},
            "schemaVersion": {"const": SCHEMA_VERSION},
            "kind": {"enum": ["debate", "onepager", "mock", "doc", "files", "critique"]},
            "run": str_,
            "title": str_,
            "file": str_,
            "created": str_,
            "date": str_,
            "whenShort": str_,
            "elapsedSecs": {"type": ["integer", "null"]},
            "shareUrl": nullable_str,
            "gistUrl": nullable_str,
            "markdown": str_,
            "participants": {"type": "array", "items": participant},
            "icons": {"type": "object", "additionalProperties": str_},
            "remainingFailures": strs,
            "debate": debate_schema,
            "critique": {
                "type": "object",
                "description": "A consolidated review and optional disclosures. Labels identify participants. Private inputs and raw turns are excluded.",
                "required": ["length", "assessment", "sections", "history"],
                "properties": {
                    "length": {"enum": ["short", "page", "full"]},
                    "subject": str_, "recommendation": str_, "rationale": str_,
                    "assessment": str_,
                    "sections": critique_sections,
                    "history": critique_sections
                }
            },
            "onepager": {
                "type": ["object", "null"],
                "properties": {
                    "content": {"type": "object"},
                    "brief": nullable_str
                }
            },
            "mock": {
                "type": ["object", "null"],
                "properties": {
                    "content": {"type": "object"},
                    "brief": nullable_str
                }
            },
            "files": {
                "type": ["object", "null"],
                "description": "kind files: the file set (title, summary, files with path, content, why and by)",
                "properties": {
                    "content": {"type": "object"},
                    "brief": nullable_str
                }
            },
    "process": process_schema
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debate::{ParticipantOut, ScoreOut, Stance};
    use crate::limits::Limits;

    fn sample_verdict(run_dir: &Path, rounds_run: u32, outcome: Outcome) -> Verdict {
        Verdict {
            schema_version: SCHEMA_VERSION,
            run: "20261205-120000-abcd".into(),
            kind: "debate".into(),
            question: "Should we use Postgres or SQLite?".into(),
            question_summary: "Postgres or SQLite?".into(),
            outcome,
            winner: if outcome == Outcome::Tie {
                None
            } else {
                Some(AgentRef {
                    agent: "claude".into(),
                    model: Some("opus".into()),
                    label: "B".into(),
                })
            },
            decision: "Use **SQLite** for now.".into(),
            detail: "Migrate when write contention appears.".into(),
            arguments: vec![
                ArgumentOut {
                    point: "Zero ops overhead.".into(),
                    by: vec![AgentRef {
                        agent: "claude".into(),
                        model: Some("opus".into()),
                        label: "B".into(),
                    }],
                },
                ArgumentOut {
                    point: "Fast local reads.".into(),
                    by: vec![
                        AgentRef {
                            agent: "claude".into(),
                            model: Some("opus".into()),
                            label: "B".into(),
                        },
                        AgentRef {
                            agent: "codex".into(),
                            model: Some("gpt-5".into()),
                            label: "C".into(),
                        },
                    ],
                },
            ],
            counterarguments: vec![
                CounterOut {
                    point: "Write locks.".into(),
                    by: vec![AgentRef {
                        agent: "agy".into(),
                        model: None,
                        label: "A".into(),
                    }],
                    response: "WAL handles our write volume.".into(),
                    status: Status::Answered,
                },
                CounterOut {
                    point: "Multi-region replication.".into(),
                    by: vec![AgentRef {
                        agent: "agy".into(),
                        model: None,
                        label: "A".into(),
                    }],
                    response: "Not needed in year one.".into(),
                    status: Status::Open,
                },
            ],
            conceded: vec!["Single-box scaling limit.".into()],
            scores: vec![
                ScoreOut {
                    agent: "claude".into(),
                    model: Some("opus".into()),
                    label: "B".into(),
                    total: 35.0,
                    evidence: 9.0,
                    logic: 8.5,
                    objection: 8.5,
                    practicality: 9.0,
                    reason: "Strong evidence.".into(),
                },
                ScoreOut {
                    agent: "codex".into(),
                    model: Some("gpt-5".into()),
                    label: "C".into(),
                    total: 33.0,
                    evidence: 8.0,
                    logic: 8.5,
                    objection: 8.0,
                    practicality: 8.5,
                    reason: "Good revision.".into(),
                },
                ScoreOut {
                    agent: "agy".into(),
                    model: None,
                    label: "A".into(),
                    total: 30.0,
                    evidence: 7.5,
                    logic: 7.5,
                    objection: 7.5,
                    practicality: 7.5,
                    reason: "Conceded cleanly.".into(),
                },
            ],
            judge: JudgeOut {
                agent: "panel".into(),
                model: None,
                mode: "panel".into(),
                source: "chosen with --judge".into(),
                was_participant: false,
            },
            roster: vec![
                "agy".into(),
                "claude".into(),
                "codex".into(),
                "ollama:qwen3".into(),
            ],
            usable: vec![
                "agy".into(),
                "claude".into(),
                "codex".into(),
                "ollama".into(),
            ],
            outside_roster: vec![],
            participants: vec![
                ParticipantOut {
                    label: "A".into(),
                    agent: "agy".into(),
                    model: None,
                    model_reason: None,
                    final_position: "Use SQLite with WAL.".into(),
                    final_stance: if rounds_run > 0 {
                        Some(Stance::Concede)
                    } else {
                        None
                    },
                    degraded: false,
                    failed: None,
                },
                ParticipantOut {
                    label: "B".into(),
                    agent: "claude".into(),
                    model: Some("opus".into()),
                    model_reason: None,
                    final_position: "Use SQLite.".into(),
                    final_stance: if rounds_run > 0 {
                        Some(Stance::Hold)
                    } else {
                        None
                    },
                    degraded: false,
                    failed: None,
                },
                ParticipantOut {
                    label: "C".into(),
                    agent: "codex".into(),
                    model: Some("gpt-5".into()),
                    model_reason: None,
                    final_position: "Use SQLite with backup cadence.".into(),
                    final_stance: if rounds_run > 0 {
                        Some(Stance::Revise)
                    } else {
                        None
                    },
                    degraded: false,
                    failed: None,
                },
                ParticipantOut {
                    label: "D".into(),
                    agent: "ollama:qwen3".into(),
                    model: Some("qwen3".into()),
                    model_reason: None,
                    final_position: String::new(),
                    final_stance: None,
                    degraded: false,
                    failed: Some("Timeout: took too long".into()),
                },
            ],
            rounds_run,
            length: Length::Page,
            limits: Limits::default(),
            files: vec![],
            movement: None,
            run_dir: run_dir.display().to_string(),
        }
    }

    fn write_turn(dir: &Path, tag: &str, label: &str, agent: &str, value: Value) {
        std::fs::create_dir_all(dir.join("turns")).unwrap();
        let rec = TurnRecord {
            status: "ok".into(),
            agent: agent.into(),
            label: label.into(),
            value: Some(value),
            raw: None,
            model: None,
            error: None,
            duration_ms: 1200,
            repaired: false,
            trimmed: false,
        };
        std::fs::write(
            dir.join("turns").join(format!("{tag}-{label}.json")),
            serde_json::to_string_pretty(&rec).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn parse_moved_by_handles_variants_and_avoids_false_positives() {
        let labels: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            parse_moved_by("B: WAL mode handles concurrency", &labels, "A"),
            (vec!["B".into()], "WAL mode handles concurrency".into())
        );
        assert_eq!(
            parse_moved_by(
                "Participant B, Participant C: solid benchmarks",
                &labels,
                "A"
            ),
            (vec!["B".into(), "C".into()], "solid benchmarks".into())
        );
        assert_eq!(
            parse_moved_by("Participant B and C", &labels, "A"),
            (vec!["B".into(), "C".into()], String::new())
        );
        assert_eq!(
            parse_moved_by("B", &labels, "A"),
            (vec!["B".into()], String::new())
        );
        // Should not treat English article "A" in free-form prose as Participant A.
        assert_eq!(
            parse_moved_by("A better latency argument from Participant C", &labels, "B"),
            (
                vec!["C".into()],
                "A better latency argument from Participant C".into()
            )
        );
        // Self-reference is ignored.
        assert_eq!(
            parse_moved_by("A: my own point", &labels, "A").0,
            Vec::<String>::new()
        );
        assert_eq!(parse_moved_by("none", &labels, "A").0, Vec::<String>::new());
    }

    #[test]
    fn derive_movement_covers_multi_round_zero_round_ties_and_dropouts() {
        let dir = std::env::temp_dir().join(format!("cadre-move-{}", crate::util::hex(6)));
        std::fs::create_dir_all(&dir).unwrap();

        // 0-round debate
        let v0 = sample_verdict(&dir, 0, Outcome::Tie);
        let m0 = derive_movement(Some(&dir), &v0);
        assert_eq!(m0.counts.dropped, 1);
        assert_eq!(m0.counts.held, 0);
        assert_eq!(m0.counts.answered_counters, 1);
        assert_eq!(m0.counts.open_counters, 1);
        assert_eq!(m0.participants[0].label, "B");
        assert_eq!(m0.participants[0].final_stance, "opened");
        assert_eq!(m0.participants[3].label, "D");
        assert_eq!(m0.participants[3].final_stance, "dropped");

        // 2-round debate with shifts and attribution
        write_turn(
            &dir,
            "opening",
            "A",
            "agy",
            json!({"position": "Use Postgres.", "claims": ["ACID"], "confidence": 0.8}),
        );
        write_turn(
            &dir,
            "opening",
            "B",
            "claude",
            json!({"position": "Use SQLite.", "claims": ["Simple"], "confidence": 0.9}),
        );
        write_turn(
            &dir,
            "opening",
            "C",
            "codex",
            json!({"position": "Use SQLite.", "claims": ["Fast"], "confidence": 0.7}),
        );
        write_turn(
            &dir,
            "rebuttal.1",
            "A",
            "agy",
            json!({"strongest_objection": "Ops overhead", "response": "Fair", "stance": "revise", "moved_by": "Participant B: zero ops", "position": "Maybe SQLite", "claims": [], "confidence": 0.6}),
        );
        write_turn(
            &dir,
            "rebuttal.2",
            "A",
            "agy",
            json!({"strongest_objection": "WAL suffices", "response": "Agreed", "stance": "concede", "moved_by": "B, C: WAL handles load", "position": "Use SQLite with WAL.", "claims": [], "confidence": 0.85}),
        );
        write_turn(
            &dir,
            "rebuttal.1",
            "B",
            "claude",
            json!({"strongest_objection": "Write locks", "response": "WAL", "stance": "hold", "moved_by": "", "position": "Use SQLite.", "claims": [], "confidence": 0.9}),
        );
        write_turn(
            &dir,
            "rebuttal.1",
            "C",
            "codex",
            json!({"strongest_objection": "Backups", "response": "Litestream", "stance": "revise", "moved_by": "B: add Litestream", "position": "Use SQLite with backup cadence.", "claims": [], "confidence": 0.8}),
        );

        let v2 = sample_verdict(&dir, 2, Outcome::Consensus);
        let m2 = derive_movement(Some(&dir), &v2);
        assert_eq!(m2.counts.held, 1);
        assert_eq!(m2.counts.revised, 1);
        assert_eq!(m2.counts.conceded, 1);
        assert_eq!(m2.counts.dropped, 1);
        let a = m2.participants.iter().find(|p| p.label == "A").unwrap();
        assert_eq!(a.steps.len(), 2);
        assert_eq!(a.final_stance, "concede");
        assert_eq!(a.moved_by_labels, vec!["B", "C"]);
        assert_eq!(a.moved_by_names, vec!["claude", "codex"]);
        assert!(a.summary_note.contains("moved by B, C"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundle_for_share_strips_local_paths_and_handles_older_runs() {
        let dir = std::env::temp_dir().join(format!("cadre-bundle-{}", crate::util::hex(6)));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let secret_cwd = "/Users/secret-machine/private-repo";
        std::fs::write(
            dir.join("run.json"),
            json!({
                "schemaVersion": SCHEMA_VERSION,
                "id": "20261205-120000-abcd",
                "created": "2026-12-05T12:00:00.000Z",
                "inputs": {
                    "kind": "debate",
                    "question": "Postgres or SQLite?",
                    "context": [],
                    "agents": ["claude", "codex"],
                    "rounds": 1,
                    "judge": "panel",
                    "judge_source": "flag",
                    "grounded": true,
                    "cwd": secret_cwd,
                    "timeout_secs": 60
                }
            })
            .to_string(),
        )
        .unwrap();
        let mut v = sample_verdict(&dir, 1, Outcome::Winner);
        v.question_summary.clear(); // simulate older run without question_summary
        v.run_dir = format!("{secret_cwd}/runs/1");
        std::fs::write(dir.join("result.json"), serde_json::to_string(&v).unwrap()).unwrap();

        let local_bundle = Bundle::for_local(&dir).unwrap();
        assert_eq!(local_bundle.bundle_version, 1);
        assert_eq!(local_bundle.kind, "debate");

        let shared = Bundle::for_share(&dir).unwrap();
        let serialized = serde_json::to_string(&shared).unwrap();
        assert_eq!(shared.bundle_version, 1);
        assert_eq!(shared.kind, "debate");
        assert!(
            !serialized.contains(secret_cwd),
            "shared bundle leaked local path: {serialized}"
        );
        assert!(shared.icons.contains_key("claude"));
        assert!(shared.share_url.is_none());

        // Legacy pre-schema-5 onepager (flat evidence) also bundles cleanly.
        let p: OnePager = serde_json::from_value(json!({
            "title": "Legacy",
            "question": "Q?",
            "answer": "**Yes**.",
            "reasons": [{
                "point": "Fast.",
                "evidence": [{"by": "A", "stance": "supports", "says": "40 ms."}]
            }],
            "next_step": "Ship."
        }))
        .unwrap();
        let opts = EmitOpts {
            format: crate::config::Format::Html,
            template: None,
            date: "5 December 2026".into(),
            run: "r1".into(),
            elapsed_secs: None,
            participants: vec![Who {
                label: "A".into(),
                agent: "claude".into(),
                model: None,
                lead: true,
            }],
            run_dir: None,
            remaining_failures: vec![],
            process: Default::default(),
        };
        let ob = Bundle::from_onepager(&p, &opts, true);
        let reasons = &ob.onepager.unwrap().content.reasons;
        assert_eq!(reasons[0].perspectives.len(), 1);
        assert_eq!(reasons[0].perspectives[0].lean, "for");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Multi-provider AI engine (Official OpenAI Sign in with ChatGPT + Official
//! Google Gemini API) and `omp` skills registry.

use std::collections::HashSet;

use anyhow::{Result, anyhow};
use uuid::Uuid;

use crate::contracts::{AiEditScope, AiProposal, ItemId, SanitizedCvBody, SectionKind};

pub mod chatgpt;
pub mod cv_builder;
pub mod cv_translator;
pub mod gemini;
pub mod provider;
pub mod skill_registry;

/// Returns `true` when an AI error message indicates that the provider's API
/// rate limit, quota, or subscription usage limit has been reached.
pub fn is_ai_limit_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("api limit reached")
        || lower.contains("usage limit reached")
        || lower.contains("rate limit")
        || lower.contains("quota exceeded")
        || lower.contains("resource_exhausted")
        || lower.contains("insufficient_quota")
        || lower.contains("too many requests")
        || lower.contains("http 429")
        || lower.contains("(429")
        || lower.contains("limit has been reached")
}

/// Computes the exact set of item IDs permitted to be modified for a given [`AiEditScope`].
///
/// - `WholeCv` returns `Ok(None)` (unrestricted within the CV body).
/// - `Section` returns `Ok(Some(ids))` containing the section ID and all child entry,
///   bullet, and skill-category IDs inside that section.
/// - `Entry` returns `Ok(Some(ids))` containing the timeline entry ID and all bullet IDs
///   inside that entry.
pub fn allowed_item_ids_for_scope(
    scope: &AiEditScope,
    body: &SanitizedCvBody,
) -> Result<Option<HashSet<ItemId>>> {
    match scope {
        AiEditScope::WholeCv => Ok(None),
        AiEditScope::Section { section_id } => {
            let sec = body
                .section(*section_id)
                .ok_or_else(|| anyhow!("Target section {section_id} not found in CV body"))?;
            let mut ids = HashSet::new();
            ids.insert(sec.id);
            match &sec.kind {
                SectionKind::Summary { .. } => {}
                SectionKind::TimelineEntries { entries } => {
                    for entry in entries {
                        ids.insert(entry.id);
                        for bullet in &entry.bullets {
                            ids.insert(bullet.id);
                        }
                    }
                }
                SectionKind::CategorizedInlineList { categories } => {
                    for cat in categories {
                        ids.insert(cat.id);
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    for item in items {
                        ids.insert(item.id);
                    }
                }
            }
            Ok(Some(ids))
        }
        AiEditScope::Entry {
            section_id,
            entry_id,
        } => {
            let sec = body
                .section(*section_id)
                .ok_or_else(|| anyhow!("Target section {section_id} not found in CV body"))?;
            let SectionKind::TimelineEntries { entries } = &sec.kind else {
                return Err(anyhow!(
                    "Target section {section_id} does not contain timeline entries"
                ));
            };
            let entry = entries
                .iter()
                .find(|e| e.id == *entry_id)
                .ok_or_else(|| anyhow!("Target timeline entry {entry_id} not found in section"))?;
            let mut ids = HashSet::new();
            ids.insert(entry.id);
            for bullet in &entry.bullets {
                ids.insert(bullet.id);
            }
            Ok(Some(ids))
        }
    }
}

/// Checks whether a parsed [`AiProposal`] is permitted by an active single-bullet or
/// scoped item-ID filter.
pub fn proposal_matches_filter(
    proposal: &AiProposal,
    only_bullet_id: Option<Uuid>,
    allowed_item_ids: Option<&HashSet<ItemId>>,
) -> bool {
    if let Some(target_id) = only_bullet_id {
        return matches!(
            proposal,
            AiProposal::BulletRewrite { bullet_id, .. } if *bullet_id == target_id
        );
    }
    if let Some(allowed) = allowed_item_ids {
        return allowed.contains(&proposal.target_item_id());
    }
    true
}

/// Builds the user prompt and optional allowed-item filter for a prompt-driven AI edit
/// targeting the entire CV, a single section, or a single timeline entry.
pub fn build_scoped_edit_prompt(
    scope: &AiEditScope,
    instruction: &str,
    body: &SanitizedCvBody,
    payload_json: &str,
) -> Result<(String, Option<HashSet<ItemId>>)> {
    let allowed = allowed_item_ids_for_scope(scope, body)?;
    let trimmed = instruction.trim();
    let effective_instruction = if trimmed.is_empty() {
        match scope {
            AiEditScope::WholeCv => {
                "Strengthen clarity, executive tone, and conciseness across the CV while preserving all facts and metrics."
            }
            AiEditScope::Section { .. } => {
                "Strengthen clarity, impact, and conciseness across this section while preserving all facts and metrics."
            }
            AiEditScope::Entry { .. } => {
                "Strengthen clarity, impact, and conciseness across this role/entry while preserving all facts and metrics."
            }
        }
    } else {
        trimmed
    };

    let language_note = match body.language {
        crate::contracts::CvLanguage::Arabic => {
            "CV Language: Arabic (العربية). Write ALL proposed text in natural, executive-grade Modern Standard Arabic — NEVER translate into English (keep established technical acronyms like Rust, AWS, Kubernetes, SQL intact)."
        }
        crate::contracts::CvLanguage::English => "CV Language: English.",
    };

    let prompt = match scope {
        AiEditScope::WholeCv => format!(
            "Task: Edit the candidate's entire CV according to the user's instruction.\n\
             {language_note}\n\
             User Instruction:\n{effective_instruction}\n\n\
             Sanitized Candidate CV (JSON):\n{payload_json}\n\n\
             INSTRUCTIONS:\n\
             1. Apply the user's instruction thoughtfully across all relevant sections, summaries, bullets, and skill categories.\n\
             2. Use `propose_bullet_rewrite`, `propose_summary_rewrite`, `reorder_skill_category_items`, and `toggle_item_visibility` (only when hiding/pruning redundant or low-signal items supports the user's request, such as compressing to fit 1 page).\n\
             3. Preserve all factual details, organizations, dates, and metrics — NEVER invent experience or numbers.\n\
             4. After emitting your tool calls, write a brief, clear summary explaining the edits you proposed."
        ),
        AiEditScope::Section { section_id } => {
            let sec = body
                .section(*section_id)
                .ok_or_else(|| anyhow!("Target section {section_id} not found in CV body"))?;
            let sec_json = serde_json::to_string_pretty(sec).unwrap_or_default();
            format!(
                "Task: Edit ONLY the target section below according to the user's instruction.\n\
                 {language_note}\n\
                 Target Section ID: {section_id}\n\
                 Target Section Title: {}\n\
                 User Instruction:\n{effective_instruction}\n\n\
                 Target Section (JSON):\n{sec_json}\n\n\
                 Full Sanitized CV Context (READ-ONLY — do NOT propose edits for items outside Target Section {section_id}):\n{payload_json}\n\n\
                 INSTRUCTIONS:\n\
                 1. ONLY emit tool calls targeting items inside Target Section `{section_id}`.\n\
                 2. Use the appropriate deterministic tools (`propose_bullet_rewrite`, `propose_summary_rewrite`, `reorder_skill_category_items`, `toggle_item_visibility`) to fulfill the user's instruction for this section.\n\
                 3. Preserve all factual details and metrics — NEVER invent experience or numbers.\n\
                 4. After emitting your tool calls, write a brief summary of what you improved in this section.",
                sec.title
            )
        }
        AiEditScope::Entry {
            section_id,
            entry_id,
        } => {
            let sec = body
                .section(*section_id)
                .ok_or_else(|| anyhow!("Target section {section_id} not found in CV body"))?;
            let SectionKind::TimelineEntries { entries } = &sec.kind else {
                return Err(anyhow!(
                    "Target section {section_id} does not contain timeline entries"
                ));
            };
            let entry = entries
                .iter()
                .find(|e| e.id == *entry_id)
                .ok_or_else(|| anyhow!("Target timeline entry {entry_id} not found in section"))?;
            let entry_json = serde_json::to_string_pretty(entry).unwrap_or_default();
            let role_label = entry
                .secondary_heading
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Role");
            format!(
                "Task: Edit ONLY the target timeline entry / role below according to the user's instruction.\n\
                 {language_note}\n\
                 Parent Section: {} ({section_id})\n\
                 Target Entry ID: {entry_id}\n\
                 Target Entry: {} — {role_label}\n\
                 User Instruction:\n{effective_instruction}\n\n\
                 Target Entry (JSON):\n{entry_json}\n\n\
                 Full Sanitized CV Context (READ-ONLY — do NOT propose edits for any other entry or section):\n{payload_json}\n\n\
                 INSTRUCTIONS:\n\
                 1. ONLY emit tool calls targeting entry `{entry_id}` or its bullets.\n\
                 2. Use `propose_bullet_rewrite` to strengthen/tighten bullets and `toggle_item_visibility` only if hiding a redundant bullet helps fulfill the user's instruction.\n\
                 3. Preserve all factual details, organizations, dates, and metrics — NEVER invent experience or numbers.\n\
                 4. After emitting your tool calls, write a brief summary of what you improved in this role.",
                sec.title, entry.primary_heading
            )
        }
    };

    Ok((prompt, allowed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{CvLanguage, SanitizedCvBody};

    #[test]
    fn allowed_item_ids_strictly_isolate_section_and_entry_scopes() {
        let body = SanitizedCvBody::starter_for_language(CvLanguage::English);
        let summary_sec = &body.sections[0];
        let exp_sec = &body.sections[1];
        let skills_sec = &body.sections[3];

        let (entry_id, bullet_id) = match &exp_sec.kind {
            SectionKind::TimelineEntries { entries } => (entries[0].id, entries[0].bullets[0].id),
            _ => panic!("expected timeline section"),
        };
        let skill_cat_id = match &skills_sec.kind {
            SectionKind::CategorizedInlineList { categories } => categories[0].id,
            _ => panic!("expected skills section"),
        };

        // WholeCv is unrestricted
        assert!(
            allowed_item_ids_for_scope(&AiEditScope::WholeCv, &body)
                .unwrap()
                .is_none()
        );

        // Section scope allows its own items and rejects other sections' items
        let sec_allowed = allowed_item_ids_for_scope(
            &AiEditScope::Section {
                section_id: exp_sec.id,
            },
            &body,
        )
        .unwrap()
        .expect("section scope returns finite id set");
        assert!(sec_allowed.contains(&exp_sec.id));
        assert!(sec_allowed.contains(&entry_id));
        assert!(sec_allowed.contains(&bullet_id));
        assert!(!sec_allowed.contains(&summary_sec.id));
        assert!(!sec_allowed.contains(&skill_cat_id));

        // Entry scope allows only that entry and its bullets, not even the parent section ID
        let entry_allowed = allowed_item_ids_for_scope(
            &AiEditScope::Entry {
                section_id: exp_sec.id,
                entry_id,
            },
            &body,
        )
        .unwrap()
        .expect("entry scope returns finite id set");
        assert!(entry_allowed.contains(&entry_id));
        assert!(entry_allowed.contains(&bullet_id));
        assert!(!entry_allowed.contains(&exp_sec.id));
        assert!(!entry_allowed.contains(&skill_cat_id));

        // Proposal filter enforces scope cleanly
        let in_scope = AiProposal::BulletRewrite {
            bullet_id,
            original: "a".into(),
            proposed: "b".into(),
            rationale: "r".into(),
        };
        let out_of_scope = AiProposal::SummaryRewrite {
            section_id: summary_sec.id,
            original: "a".into(),
            proposed: "b".into(),
        };
        assert!(proposal_matches_filter(
            &in_scope,
            None,
            Some(&entry_allowed)
        ));
        assert!(!proposal_matches_filter(
            &out_of_scope,
            None,
            Some(&entry_allowed)
        ));
    }

    #[test]
    fn build_scoped_edit_prompt_errors_on_unknown_ids_and_preserves_arabic_directive() {
        let ar_body = SanitizedCvBody::starter_for_language(CvLanguage::Arabic);
        let json = serde_json::to_string(&ar_body).unwrap();
        let (prompt, allowed) = build_scoped_edit_prompt(
            &AiEditScope::WholeCv,
            "اختصر السيرة الذاتية في صفحة واحدة",
            &ar_body,
            &json,
        )
        .unwrap();
        assert!(allowed.is_none());
        assert!(prompt.contains("Arabic"));
        assert!(prompt.contains("اختصر السيرة الذاتية في صفحة واحدة"));

        let missing = build_scoped_edit_prompt(
            &AiEditScope::Section {
                section_id: Uuid::new_v4(),
            },
            "tighten",
            &ar_body,
            &json,
        );
        assert!(missing.is_err());
    }
}

//! Full-CV AI translation engine (English ↔ Arabic).
//!
//! Translates an entire [`CvDocument`]'s body (sections, summary, timeline
//! entries, dates, bullets, and skill categories) between [`CvLanguage::English`]
//! and [`CvLanguage::Arabic`] using the active [`AiOrchestrator`] (ChatGPT or
//! Google Gemini) while preserving every structural item, visibility toggle,
//! date flag, and Root → Child lineage link.
//!
//! Zero-trust invariants:
//! - Personal contact PII (`full_name`, `email`, `phone`, `location`, social
//!   links, custom fields) is NEVER sent to the AI provider.
//! - The outbound CV body and any optional user instructions are scrubbed
//!   through [`PrivacyGuard`] before leaving the device.
//! - The optional role headline (`headline_job_title`) is only included for
//!   translation when [`PrivacyGuard::scan`] reports zero PII matches.

use std::collections::HashMap;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ai::cv_builder::scrub_freeform_prompt;
use crate::contracts::{
    AiOrchestrator, BulletItem, CvDocument, CvLanguage, CvSection, ItemId, PiiContactHeader,
    PrivacyGuard, SanitizedCvBody, SectionKind, SkillCategoryItem, TimelineEntry,
};

static RE_REDACTION_TOKEN: OnceLock<Regex> = OnceLock::new();

fn re_redaction_token() -> &'static Regex {
    RE_REDACTION_TOKEN
        .get_or_init(|| Regex::new(r"\[REDACTED_PII_\d+\]").expect("valid redaction token regex"))
}

/// Target save destination for a translated CV.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TranslateDestination {
    /// Branch as a linked Child Sub-Variation under the source Master CV.
    #[default]
    Variation,
    /// Save as a standalone new Root Master CV.
    NewMaster,
}

/// Result produced by [`translate_cv_with_ai`].
#[derive(Debug, Clone, PartialEq)]
pub struct TranslatedCvResult {
    /// Optional translated document title suggested by the model.
    pub translated_title: Option<String>,
    /// Optional translated non-PII professional headline for the local header.
    pub translated_headline: Option<String>,
    /// Translated CV body preserving the source document's exact item IDs,
    /// visibility flags, and ordering, with `language = target_language`.
    pub body: SanitizedCvBody,
    /// Total PII matches redacted from outbound text prior to AI transmission.
    pub text_redactions: usize,
    /// Number of text fields updated from the AI response.
    pub translated_fields: usize,
}

/// Produces a clean fallback title for a translated CV without stacking
/// repeated `(Arabic)` / `(English)` suffixes on round-trip translations.
pub fn default_translated_title(source_title: &str, target_language: CvLanguage) -> String {
    let mut base = source_title.trim();
    for suffix in [
        "(English)",
        "(Arabic)",
        "(EN)",
        "(AR)",
        "(عربي)",
        "(العربية)",
        "— English",
        "— Arabic",
        "— العربية",
        "- English",
        "- Arabic",
        "- العربية",
    ] {
        if let Some(stripped) = base.strip_suffix(suffix) {
            base = stripped.trim();
        }
    }
    let clean_base = if base.is_empty() {
        match target_language {
            CvLanguage::English => "Translated CV",
            CvLanguage::Arabic => "السيرة الذاتية",
        }
    } else {
        base
    };
    match target_language {
        CvLanguage::English => format!("{clean_base} (English)"),
        CvLanguage::Arabic => format!("{clean_base} (العربية)"),
    }
}

/// Deep-clones `body` with fresh UUIDs on every section, entry, bullet, and
/// skill category.
///
/// - `preserve_origin = false` detaches all `origin_item_id` links (for a standalone Master CV).
/// - `preserve_origin = true` retains existing `origin_item_id` links (for a Child Sub-Variation
///   branched from another Child Sub-Variation under the same Master CV).
pub fn rekey_body_fresh(body: &SanitizedCvBody, preserve_origin: bool) -> SanitizedCvBody {
    let map_origin = |origin: Option<ItemId>| if preserve_origin { origin } else { None };
    let sections = body
        .sections
        .iter()
        .map(|sec| {
            let kind = match &sec.kind {
                SectionKind::Summary { text } => SectionKind::Summary { text: text.clone() },
                SectionKind::TimelineEntries { entries } => SectionKind::TimelineEntries {
                    entries: entries
                        .iter()
                        .map(|entry| TimelineEntry {
                            id: Uuid::new_v4(),
                            origin_item_id: map_origin(entry.origin_item_id),
                            enabled: entry.enabled,
                            primary_heading: entry.primary_heading.clone(),
                            secondary_heading: entry.secondary_heading.clone(),
                            start_date: entry.start_date.clone(),
                            end_date: entry.end_date.clone(),
                            is_current: entry.is_current,
                            bullets: entry
                                .bullets
                                .iter()
                                .map(|b| BulletItem {
                                    id: Uuid::new_v4(),
                                    origin_item_id: map_origin(b.origin_item_id),
                                    enabled: b.enabled,
                                    text: b.text.clone(),
                                })
                                .collect(),
                            tags: entry.tags.clone(),
                        })
                        .collect(),
                },
                SectionKind::CategorizedInlineList { categories } => {
                    SectionKind::CategorizedInlineList {
                        categories: categories
                            .iter()
                            .map(|cat| SkillCategoryItem {
                                id: Uuid::new_v4(),
                                origin_item_id: map_origin(cat.origin_item_id),
                                enabled: cat.enabled,
                                category_label: cat.category_label.clone(),
                                separator: cat.separator.clone(),
                                items: cat.items.clone(),
                            })
                            .collect(),
                    }
                }
                SectionKind::SimpleBulletList { items } => SectionKind::SimpleBulletList {
                    items: items
                        .iter()
                        .map(|b| BulletItem {
                            id: Uuid::new_v4(),
                            origin_item_id: map_origin(b.origin_item_id),
                            enabled: b.enabled,
                            text: b.text.clone(),
                        })
                        .collect(),
                },
            };
            CvSection {
                id: Uuid::new_v4(),
                origin_item_id: map_origin(sec.origin_item_id),
                title: sec.title.clone(),
                enabled: sec.enabled,
                kind,
            }
        })
        .collect();

    SanitizedCvBody {
        language: body.language,
        sections,
    }
}

/// Applies translated text and language metadata from `translated_source_body`
/// (which carries the root Master CV's item IDs) onto a newly branched
/// `child_body` whose items link back via `origin_item_id`, keeping every
/// fresh child UUID and Root → Child lineage link intact.
pub fn apply_translated_body_to_branched_child(
    child_body: &mut SanitizedCvBody,
    translated_source_body: &SanitizedCvBody,
) {
    child_body.language = translated_source_body.language;
    let src_secs_by_id: HashMap<ItemId, &CvSection> = translated_source_body
        .sections
        .iter()
        .map(|s| (s.id, s))
        .collect();

    for (sec_idx, child_sec) in child_body.sections.iter_mut().enumerate() {
        let Some(src_sec) = child_sec
            .origin_item_id
            .and_then(|oid| src_secs_by_id.get(&oid).copied())
            .or_else(|| translated_source_body.sections.get(sec_idx))
        else {
            continue;
        };

        child_sec.title = src_sec.title.clone();
        child_sec.enabled = src_sec.enabled;

        match (&mut child_sec.kind, &src_sec.kind) {
            (SectionKind::Summary { text }, SectionKind::Summary { text: src_text }) => {
                *text = src_text.clone();
            }
            (
                SectionKind::TimelineEntries { entries },
                SectionKind::TimelineEntries {
                    entries: src_entries,
                },
            ) => {
                let src_entries_by_id: HashMap<ItemId, &TimelineEntry> =
                    src_entries.iter().map(|e| (e.id, e)).collect();
                for (entry_idx, child_entry) in entries.iter_mut().enumerate() {
                    let Some(src_entry) = child_entry
                        .origin_item_id
                        .and_then(|oid| src_entries_by_id.get(&oid).copied())
                        .or_else(|| src_entries.get(entry_idx))
                    else {
                        continue;
                    };
                    child_entry.primary_heading = src_entry.primary_heading.clone();
                    child_entry.secondary_heading = src_entry.secondary_heading.clone();
                    child_entry.start_date = src_entry.start_date.clone();
                    child_entry.end_date = src_entry.end_date.clone();
                    child_entry.is_current = src_entry.is_current;
                    child_entry.enabled = src_entry.enabled;

                    let src_bullets_by_id: HashMap<ItemId, &BulletItem> =
                        src_entry.bullets.iter().map(|b| (b.id, b)).collect();
                    for (b_idx, child_b) in child_entry.bullets.iter_mut().enumerate() {
                        if let Some(src_b) = child_b
                            .origin_item_id
                            .and_then(|oid| src_bullets_by_id.get(&oid).copied())
                            .or_else(|| src_entry.bullets.get(b_idx))
                        {
                            child_b.text = src_b.text.clone();
                            child_b.enabled = src_b.enabled;
                        }
                    }
                }
            }
            (
                SectionKind::CategorizedInlineList { categories },
                SectionKind::CategorizedInlineList {
                    categories: src_cats,
                },
            ) => {
                let src_cats_by_id: HashMap<ItemId, &SkillCategoryItem> =
                    src_cats.iter().map(|c| (c.id, c)).collect();
                for (cat_idx, child_cat) in categories.iter_mut().enumerate() {
                    if let Some(src_cat) = child_cat
                        .origin_item_id
                        .and_then(|oid| src_cats_by_id.get(&oid).copied())
                        .or_else(|| src_cats.get(cat_idx))
                    {
                        child_cat.category_label = src_cat.category_label.clone();
                        child_cat.separator = src_cat.separator.clone();
                        child_cat.items = src_cat.items.clone();
                        child_cat.enabled = src_cat.enabled;
                    }
                }
            }
            (
                SectionKind::SimpleBulletList { items },
                SectionKind::SimpleBulletList { items: src_items },
            ) => {
                let src_items_by_id: HashMap<ItemId, &BulletItem> =
                    src_items.iter().map(|b| (b.id, b)).collect();
                for (b_idx, child_b) in items.iter_mut().enumerate() {
                    if let Some(src_b) = child_b
                        .origin_item_id
                        .and_then(|oid| src_items_by_id.get(&oid).copied())
                        .or_else(|| src_items.get(b_idx))
                    {
                        child_b.text = src_b.text.clone();
                        child_b.enabled = src_b.enabled;
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Outbound Compact Translation Payload & Prompts
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct OutboundTranslationPayload<'a> {
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    headline: Option<&'a str>,
    sections: Vec<OutboundSection<'a>>,
}

#[derive(Debug, Serialize)]
struct OutboundSection<'a> {
    id: String,
    kind: &'static str,
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    entries: Vec<OutboundEntry<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    categories: Vec<OutboundCategory<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<OutboundBullet<'a>>,
}

#[derive(Debug, Serialize)]
struct OutboundEntry<'a> {
    id: String,
    primary_heading: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    secondary_heading: Option<&'a str>,
    start_date: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_date: Option<&'a str>,
    bullets: Vec<OutboundBullet<'a>>,
}

#[derive(Debug, Serialize)]
struct OutboundCategory<'a> {
    id: String,
    category_label: &'a str,
    items: &'a [String],
}

#[derive(Debug, Serialize)]
struct OutboundBullet<'a> {
    id: String,
    text: &'a str,
}

fn serialize_outbound_payload(
    title: &str,
    headline: Option<&str>,
    body: &SanitizedCvBody,
) -> Result<String> {
    let sections = body
        .sections
        .iter()
        .map(|sec| match &sec.kind {
            SectionKind::Summary { text } => OutboundSection {
                id: sec.id.to_string(),
                kind: "summary",
                title: &sec.title,
                text: Some(text.as_str()),
                entries: Vec::new(),
                categories: Vec::new(),
                items: Vec::new(),
            },
            SectionKind::TimelineEntries { entries } => OutboundSection {
                id: sec.id.to_string(),
                kind: "timeline_entries",
                title: &sec.title,
                text: None,
                entries: entries
                    .iter()
                    .map(|e| OutboundEntry {
                        id: e.id.to_string(),
                        primary_heading: &e.primary_heading,
                        secondary_heading: e.secondary_heading.as_deref(),
                        start_date: &e.start_date,
                        end_date: e.end_date.as_deref(),
                        bullets: e
                            .bullets
                            .iter()
                            .map(|b| OutboundBullet {
                                id: b.id.to_string(),
                                text: &b.text,
                            })
                            .collect(),
                    })
                    .collect(),
                categories: Vec::new(),
                items: Vec::new(),
            },
            SectionKind::CategorizedInlineList { categories } => OutboundSection {
                id: sec.id.to_string(),
                kind: "categorized_inline_list",
                title: &sec.title,
                text: None,
                entries: Vec::new(),
                categories: categories
                    .iter()
                    .map(|c| OutboundCategory {
                        id: c.id.to_string(),
                        category_label: &c.category_label,
                        items: &c.items,
                    })
                    .collect(),
                items: Vec::new(),
            },
            SectionKind::SimpleBulletList { items } => OutboundSection {
                id: sec.id.to_string(),
                kind: "simple_bullet_list",
                title: &sec.title,
                text: None,
                entries: Vec::new(),
                categories: Vec::new(),
                items: items
                    .iter()
                    .map(|b| OutboundBullet {
                        id: b.id.to_string(),
                        text: &b.text,
                    })
                    .collect(),
            },
        })
        .collect();

    let payload = OutboundTranslationPayload {
        title,
        headline,
        sections,
    };
    serde_json::to_string_pretty(&payload).context("Failed to serialize translation payload")
}

/// Builds the system and user prompts for full-CV translation.
pub fn build_cv_translation_prompts(
    source_title: &str,
    safe_headline: Option<&str>,
    scrubbed_body: &SanitizedCvBody,
    target_language: CvLanguage,
    extra_instructions: Option<&str>,
) -> Result<(String, String)> {
    let payload_json = serialize_outbound_payload(source_title, safe_headline, scrubbed_body)?;

    let (direction_label, style_rules) = match target_language {
        CvLanguage::Arabic => (
            "English to Arabic (العربية)",
            r#"- Write natural, executive-grade Modern Standard Arabic (العربية الفصحى المهنية) suitable for senior CVs in MENA and international organizations.
- Localize standard section headings cleanly (e.g., "Professional Experience" -> "الخبرات المهنية", "Education" -> "التعليم", "Skills & Others" -> "المهارات وغيرها", "Certifications & Awards" -> "الشهادات والجوائز").
- Localize calendar months in `start_date` and `end_date` into Arabic (e.g., "Mar 2021" -> "مارس 2021", "Sep 2018" -> "سبتمبر 2018"), keeping Western Arabic numerals (2021, 40%, 60+) clear and consistent.
- Preserve established technical acronyms, programming languages, security/cloud tools, frameworks, certification codes, and well-known brand/company names accurately (e.g., Rust, Python, AWS, Kubernetes, Splunk, OSCP, ISO/IEC 27001, CrowdStrike) alongside smooth Arabic phrasing."#,
        ),
        CvLanguage::English => (
            "Arabic to English",
            r#"- Write crisp, concise, ATS-ready executive English using strong action verbs for bullet points.
- Localize standard section headings cleanly (e.g., "الخبرات المهنية" -> "Professional Experience", "التعليم" -> "Education", "المهارات وغيرها" -> "Skills & Others", "الشهادات والجوائز" -> "Certifications & Awards").
- Localize Arabic calendar months in `start_date` and `end_date` into concise English abbreviations (e.g., "مارس 2021" -> "Mar 2021", "سبتمبر 2018" -> "Sep 2018").
- Keep company, university, and credential names accurate and natural in English without altering facts or numbers."#,
        ),
    };

    let system_prompt = format!(
        r#"You are VanguardCV's executive bilingual CV translator ({direction_label}).
Translate EVERY section, heading, role, date, summary, bullet point, and skill item in the provided CV JSON into {target_name}.

CRITICAL INTEGRITY RULES:
1. PRESERVE EVERY ID & ITEM: Keep EVERY `id` UUID string verbatim and include EVERY section, entry, bullet, and skill category in the exact same order. NEVER drop, merge, split, or skip any item.
2. ZERO FABRICATION: Preserve every metric, number, timeframe, company, degree, and factual claim faithfully — never invent or exaggerate achievements.
3. ZERO-TRUST PRIVACY: Do NOT invent personal contact info, and never echo `[REDACTED_PII_...]` placeholder tokens into translated prose.
4. TRANSLATION CRAFT:
{style_rules}
5. STRICT JSON ONLY: Output ONLY a single valid JSON object matching this exact schema (no markdown code fences, no commentary outside JSON):

{{
  "translated_title": "Translated CV document title",
  "translated_headline": "Translated professional headline (or null if none was supplied)",
  "sections": [
    {{
      "id": "<exact section UUID>",
      "title": "Translated section title",
      "text": "Translated summary text (for summary sections only)",
      "entries": [
        {{
          "id": "<exact entry UUID>",
          "primary_heading": "Translated organization / company / university",
          "secondary_heading": "Translated job title / degree (or null)",
          "start_date": "Localized start date",
          "end_date": "Localized end date (or null)",
          "bullets": [
            {{ "id": "<exact bullet UUID>", "text": "Translated bullet text" }}
          ]
        }}
      ],
      "categories": [
        {{
          "id": "<exact category UUID>",
          "category_label": "Translated category label",
          "items": ["Translated skill 1", "Translated skill 2"]
        }}
      ],
      "items": [
        {{ "id": "<exact bullet UUID>", "text": "Translated list item" }}
      ]
    }}
  ]
}}"#,
        target_name = target_language.display_name(),
    );

    let mut user_parts = vec![
        format!(
            "Source language: {} -> Target language: {}",
            scrubbed_body.language.display_name(),
            target_language.display_name()
        ),
    ];

    if let Some(notes) = extra_instructions.map(str::trim).filter(|s| !s.is_empty()) {
        user_parts.push(format!("User translation preferences:\n{notes}"));
    }

    user_parts.push(format!("Source CV JSON to translate:\n{payload_json}"));
    user_parts.push(
        "Return ONLY the strict JSON object with every `id` preserved verbatim.".to_string(),
    );

    Ok((system_prompt, user_parts.join("\n\n")))
}

// ---------------------------------------------------------------------------
// Response Parsing & Structure-Preserving Application
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawTranslatedCv {
    #[serde(default, alias = "title")]
    translated_title: Option<String>,
    #[serde(default, alias = "headline")]
    translated_headline: Option<String>,
    #[serde(default)]
    sections: Vec<RawTranslatedSection>,
}

#[derive(Debug, Deserialize)]
struct RawTranslatedSection {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    entries: Vec<RawTranslatedEntry>,
    #[serde(default)]
    categories: Vec<RawTranslatedCategory>,
    #[serde(default)]
    items: Vec<FlexibleTranslatedBullet>,
}

#[derive(Debug, Deserialize)]
struct RawTranslatedEntry {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    primary_heading: Option<String>,
    #[serde(default)]
    secondary_heading: Option<String>,
    #[serde(default)]
    start_date: Option<String>,
    #[serde(default)]
    end_date: Option<String>,
    #[serde(default)]
    bullets: Vec<FlexibleTranslatedBullet>,
}

#[derive(Debug, Deserialize)]
struct RawTranslatedCategory {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    category_label: Option<String>,
    #[serde(default)]
    items: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum FlexibleTranslatedBullet {
    Obj {
        #[serde(default)]
        id: Option<String>,
        #[serde(default, alias = "content", alias = "value")]
        text: String,
    },
    Text(String),
}

impl FlexibleTranslatedBullet {
    fn id_uuid(&self) -> Option<Uuid> {
        match self {
            Self::Obj { id, .. } => id.as_deref().and_then(|s| Uuid::parse_str(s.trim()).ok()),
            Self::Text(_) => None,
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Obj { text, .. } => text,
            Self::Text(s) => s,
        }
    }
}

fn clean_translated_text(raw: &str) -> String {
    let stripped = re_redaction_token().replace_all(raw, "");
    let mut out = String::with_capacity(stripped.len());
    let mut prev_space = false;
    for ch in stripped.trim().chars() {
        if ch == '\r' {
            continue;
        }
        if ch.is_whitespace() && ch != '\n' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn extract_json_object(raw: &str) -> Result<&str> {
    let trimmed = raw.trim();
    let stripped = if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest
            .split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(rest);
        after_lang
            .trim()
            .strip_suffix("```")
            .unwrap_or(after_lang)
            .trim()
    } else {
        trimmed
    };

    let start = stripped
        .find('{')
        .ok_or_else(|| anyhow!("AI response did not contain a JSON object."))?;
    let end = stripped
        .rfind('}')
        .ok_or_else(|| anyhow!("AI response JSON object was truncated."))?;
    if end < start {
        bail!("AI response contained malformed JSON boundaries.");
    }
    Ok(&stripped[start..=end])
}

fn localized_separator(current: &str, target_language: CvLanguage) -> String {
    match target_language {
        CvLanguage::Arabic => {
            if current.trim().is_empty() || current.trim() == "," {
                "، ".to_string()
            } else {
                current.to_string()
            }
        }
        CvLanguage::English => {
            if current.trim().is_empty() || current.trim() == "،" {
                ", ".to_string()
            } else {
                current.to_string()
            }
        }
    }
}

fn apply_bullet_translations(
    target_bullets: &mut [BulletItem],
    raw_bullets: &[FlexibleTranslatedBullet],
) -> usize {
    let by_id: HashMap<Uuid, &FlexibleTranslatedBullet> = raw_bullets
        .iter()
        .filter_map(|b| b.id_uuid().map(|id| (id, b)))
        .collect();
    let positional_ok = raw_bullets.len() == target_bullets.len();
    let mut updated = 0;

    for (idx, bullet) in target_bullets.iter_mut().enumerate() {
        let matched = by_id
            .get(&bullet.id)
            .copied()
            .or_else(|| positional_ok.then(|| &raw_bullets[idx]));
        if let Some(raw_b) = matched {
            let cleaned = clean_translated_text(raw_b.text());
            if !cleaned.is_empty() {
                bullet.text = cleaned;
                updated += 1;
            }
        }
    }
    updated
}

/// Parses the AI JSON response and applies all translations onto a clone of
/// `source_body`, preserving every section/entry/bullet/category UUID, enabled
/// flag, ordering, and `is_current` state.
pub fn apply_translation_json(
    raw: &str,
    source_body: &SanitizedCvBody,
    target_language: CvLanguage,
) -> Result<TranslatedCvResult> {
    let json_slice = extract_json_object(raw)?;
    let parsed: RawTranslatedCv = serde_json::from_str(json_slice)
        .context("AI returned JSON that did not match the expected CV translation schema")?;

    let mut body = source_body.clone();
    body.language = target_language;

    let raw_secs_by_id: HashMap<Uuid, &RawTranslatedSection> = parsed
        .sections
        .iter()
        .filter_map(|s| {
            s.id.as_deref()
                .and_then(|id| Uuid::parse_str(id.trim()).ok())
                .map(|uuid| (uuid, s))
        })
        .collect();
    let sec_positional_ok = parsed.sections.len() == body.sections.len();
    let mut translated_fields = 0usize;

    for (sec_idx, sec) in body.sections.iter_mut().enumerate() {
        let matched_sec = raw_secs_by_id
            .get(&sec.id)
            .copied()
            .or_else(|| sec_positional_ok.then(|| &parsed.sections[sec_idx]));
        let Some(raw_sec) = matched_sec else {
            continue;
        };

        if let Some(title) = raw_sec
            .title
            .as_deref()
            .map(clean_translated_text)
            .filter(|s| !s.is_empty())
        {
            sec.title = title;
            translated_fields += 1;
        }

        match &mut sec.kind {
            SectionKind::Summary { text } => {
                if let Some(t) = raw_sec
                    .text
                    .as_deref()
                    .map(clean_translated_text)
                    .filter(|s| !s.is_empty())
                {
                    *text = t;
                    translated_fields += 1;
                }
            }
            SectionKind::TimelineEntries { entries } => {
                let raw_entries_by_id: HashMap<Uuid, &RawTranslatedEntry> = raw_sec
                    .entries
                    .iter()
                    .filter_map(|e| {
                        e.id.as_deref()
                            .and_then(|id| Uuid::parse_str(id.trim()).ok())
                            .map(|uuid| (uuid, e))
                    })
                    .collect();
                let entry_positional_ok = raw_sec.entries.len() == entries.len();

                for (entry_idx, entry) in entries.iter_mut().enumerate() {
                    let matched_entry = raw_entries_by_id
                        .get(&entry.id)
                        .copied()
                        .or_else(|| entry_positional_ok.then(|| &raw_sec.entries[entry_idx]));
                    let Some(raw_entry) = matched_entry else {
                        continue;
                    };

                    if let Some(p) = raw_entry
                        .primary_heading
                        .as_deref()
                        .map(clean_translated_text)
                        .filter(|s| !s.is_empty())
                    {
                        entry.primary_heading = p;
                        translated_fields += 1;
                    }
                    if entry.secondary_heading.is_some()
                        && let Some(s) = raw_entry
                            .secondary_heading
                            .as_deref()
                            .map(clean_translated_text)
                            .filter(|s| !s.is_empty())
                    {
                        entry.secondary_heading = Some(s);
                        translated_fields += 1;
                    }
                    if !entry.start_date.trim().is_empty()
                        && let Some(sd) = raw_entry
                            .start_date
                            .as_deref()
                            .map(clean_translated_text)
                            .filter(|s| !s.is_empty())
                    {
                        entry.start_date = sd;
                        translated_fields += 1;
                    }
                    if !entry.is_current
                        && entry.end_date.is_some()
                        && let Some(ed) = raw_entry
                            .end_date
                            .as_deref()
                            .map(clean_translated_text)
                            .filter(|s| !s.is_empty())
                    {
                        entry.end_date = Some(ed);
                        translated_fields += 1;
                    }

                    translated_fields +=
                        apply_bullet_translations(&mut entry.bullets, &raw_entry.bullets);
                }
            }
            SectionKind::CategorizedInlineList { categories } => {
                let raw_cats_by_id: HashMap<Uuid, &RawTranslatedCategory> = raw_sec
                    .categories
                    .iter()
                    .filter_map(|c| {
                        c.id.as_deref()
                            .and_then(|id| Uuid::parse_str(id.trim()).ok())
                            .map(|uuid| (uuid, c))
                    })
                    .collect();
                let cat_positional_ok = raw_sec.categories.len() == categories.len();

                for (cat_idx, cat) in categories.iter_mut().enumerate() {
                    cat.separator = localized_separator(&cat.separator, target_language);
                    let matched_cat = raw_cats_by_id
                        .get(&cat.id)
                        .copied()
                        .or_else(|| cat_positional_ok.then(|| &raw_sec.categories[cat_idx]));
                    let Some(raw_cat) = matched_cat else {
                        continue;
                    };

                    if let Some(lbl) = raw_cat
                        .category_label
                        .as_deref()
                        .map(clean_translated_text)
                        .filter(|s| !s.is_empty())
                    {
                        cat.category_label = lbl;
                        translated_fields += 1;
                    }
                    let translated_items: Vec<String> = raw_cat
                        .items
                        .iter()
                        .map(|s| clean_translated_text(s))
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !translated_items.is_empty() {
                        cat.items = translated_items;
                        translated_fields += 1;
                    }
                }
            }
            SectionKind::SimpleBulletList { items } => {
                translated_fields += apply_bullet_translations(items, &raw_sec.items);
            }
        }
    }

    if !body.sections.is_empty() && translated_fields == 0 {
        bail!("AI returned a response with no matching translated CV fields. Please try again.");
    }

    let translated_title = parsed
        .translated_title
        .as_deref()
        .map(clean_translated_text)
        .filter(|s| !s.is_empty());
    let translated_headline = parsed
        .translated_headline
        .as_deref()
        .map(clean_translated_text)
        .filter(|s| !s.is_empty());

    Ok(TranslatedCvResult {
        translated_title,
        translated_headline,
        body,
        text_redactions: 0,
        translated_fields,
    })
}

/// Executes a full zero-trust CV translation through the active [`AiOrchestrator`].
pub async fn translate_cv_with_ai(
    ai: &dyn AiOrchestrator,
    scrubber: &dyn PrivacyGuard,
    source_doc: &CvDocument,
    target_language: CvLanguage,
    extra_instructions: Option<&str>,
) -> Result<TranslatedCvResult> {
    if source_doc.body.sections.is_empty() {
        bail!("This CV has no sections to translate yet.");
    }

    // 1. Scrub the CV body against the local PII contact header via PrivacyGuard.
    let scrubbed = scrubber.scrub(&source_doc.body, &source_doc.pii_header)?;
    let mut total_redactions = scrubbed.redaction_count;

    // 2. Keep document title and optional headline strictly free of PII.
    let safe_title = if scrubber
        .scan(&source_doc.title, &source_doc.pii_header)
        .is_empty()
    {
        source_doc.title.clone()
    } else {
        "Master CV".to_string()
    };

    let safe_headline = source_doc
        .pii_header
        .headline_job_title
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty() && scrubber.scan(h, &source_doc.pii_header).is_empty());

    // 3. Scrub optional user translation notes too.
    let scrubbed_notes = match extra_instructions
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(notes) => {
            let (clean, count) = scrub_freeform_prompt(notes, scrubber)?;
            total_redactions += count;
            Some(clean)
        }
        None => None,
    };

    let (system_prompt, user_prompt) = build_cv_translation_prompts(
        &safe_title,
        safe_headline,
        &scrubbed.body,
        target_language,
        scrubbed_notes.as_deref(),
    )?;

    let raw_reply = ai
        .complete_structured_prompt(system_prompt, user_prompt)
        .await?;

    let mut result = apply_translation_json(&raw_reply, &source_doc.body, target_language)?;
    result.text_redactions = total_redactions;

    // Reject translated headline if the model somehow echoed any stray email/phone/URL.
    if let Some(ref headline) = result.translated_headline
        && !scrubber
            .scan(headline, &PiiContactHeader::default())
            .is_empty()
    {
        result.translated_headline = None;
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;

    use super::*;
    use crate::contracts::{
        AiConfig, AiEventSink, AiProposal, InlineRewriteRequest, ScopedAiEditRequest,
        ScrubbedPayload, VariationOutcome, VariationRequest,
    };
    use crate::mocks::sample_root_document;
    use crate::privacy::scrubber::PiiScrubber;

    #[test]
    fn default_translated_title_avoids_stacking_language_suffixes() {
        assert_eq!(
            default_translated_title("Security Master", CvLanguage::Arabic),
            "Security Master (العربية)"
        );
        assert_eq!(
            default_translated_title("Security Master (العربية)", CvLanguage::English),
            "Security Master (English)"
        );
        assert_eq!(
            default_translated_title("Security Master (English)", CvLanguage::Arabic),
            "Security Master (العربية)"
        );
    }

    #[test]
    fn translate_english_to_arabic_preserves_ids_enabled_flags_and_localizes_separators() {
        let mut body = SanitizedCvBody::starter_for_language(CvLanguage::English);
        // Disable second bullet to verify visibility state survives translation verbatim.
        let summary_id = body.sections[0].id;
        let exp_id = body.sections[1].id;
        let skills_id = body.sections[3].id;
        let certs_id = body.sections[4].id;

        let (entry_id, b0_id, b1_id) = match &mut body.sections[1].kind {
            SectionKind::TimelineEntries { entries } => {
                entries[0].bullets[1].enabled = false;
                (
                    entries[0].id,
                    entries[0].bullets[0].id,
                    entries[0].bullets[1].id,
                )
            }
            _ => panic!("expected timeline"),
        };
        let cat0_id = match &body.sections[3].kind {
            SectionKind::CategorizedInlineList { categories } => categories[0].id,
            _ => panic!("expected skills"),
        };
        let cert_b_id = match &body.sections[4].kind {
            SectionKind::SimpleBulletList { items } => items[0].id,
            _ => panic!("expected bullet list"),
        };

        let mock_json = serde_json::json!({
            "translated_title": "السيرة الذاتية - مهندس أمن سيبراني",
            "translated_headline": "مهندس أمن سيبراني",
            "sections": [
                {
                    "id": summary_id.to_string(),
                    "title": "الملخص المهني",
                    "text": "خبير أمن سيبراني متخصص في اختبار الاختراق."
                },
                {
                    "id": exp_id.to_string(),
                    "title": "الخبرات المهنية",
                    "entries": [{
                        "id": entry_id.to_string(),
                        "primary_heading": "شركة التقنية",
                        "secondary_heading": "مهندس أمن معلومات",
                        "start_date": "يناير 2023",
                        "end_date": null,
                        "bullets": [
                            { "id": b0_id.to_string(), "text": "قيادة اختبارات الاختراق السحابية." },
                            { "id": b1_id.to_string(), "text": "تطوير أدوات الأتمتة بلغة Rust." }
                        ]
                    }]
                },
                {
                    "id": skills_id.to_string(),
                    "title": "المهارات وغيرها",
                    "categories": [{
                        "id": cat0_id.to_string(),
                        "category_label": "المهارات التقنية",
                        "items": ["Rust", "Python", "AWS"]
                    }]
                },
                {
                    "id": certs_id.to_string(),
                    "title": "الشهادات والجوائز",
                    "items": [
                        { "id": cert_b_id.to_string(), "text": "شهادة OSCP — OffSec (2024)" }
                    ]
                }
            ]
        })
        .to_string();

        let res = apply_translation_json(&mock_json, &body, CvLanguage::Arabic)
            .expect("apply translation");

        assert_eq!(res.body.language, CvLanguage::Arabic);
        assert_eq!(
            res.translated_title.as_deref(),
            Some("السيرة الذاتية - مهندس أمن سيبراني")
        );
        assert_eq!(res.body.sections[0].id, summary_id);
        assert_eq!(res.body.sections[0].title, "الملخص المهني");
        match &res.body.sections[1].kind {
            SectionKind::TimelineEntries { entries } => {
                assert_eq!(entries[0].id, entry_id);
                assert!(entries[0].is_current);
                assert_eq!(entries[0].start_date, "يناير 2023");
                assert_eq!(entries[0].bullets[0].id, b0_id);
                assert!(entries[0].bullets[0].enabled);
                assert_eq!(entries[0].bullets[1].id, b1_id);
                assert!(!entries[0].bullets[1].enabled);
                assert_eq!(entries[0].bullets[1].text, "تطوير أدوات الأتمتة بلغة Rust.");
            }
            _ => panic!("expected timeline"),
        }
        match &res.body.sections[3].kind {
            SectionKind::CategorizedInlineList { categories } => {
                assert_eq!(categories[0].separator, "، ");
                assert_eq!(categories[0].category_label, "المهارات التقنية");
                assert_eq!(categories[0].items, vec!["Rust", "Python", "AWS"]);
            }
            _ => panic!("expected skills"),
        }
    }

    #[test]
    fn arabic_to_english_supports_fenced_positional_fallback_and_strips_redaction_tokens() {
        let body = SanitizedCvBody {
            language: CvLanguage::Arabic,
            sections: vec![CvSection {
                id: Uuid::new_v4(),
                origin_item_id: None,
                title: "الشهادات".to_string(),
                enabled: true,
                kind: SectionKind::SimpleBulletList {
                    items: vec![BulletItem::new("شهادة أمن الشبكات")],
                },
            }],
        };

        let fenced = r#"```json
        {
          "translated_title": "Security Master",
          "sections": [
            {
              "title": "Certifications",
              "items": ["Network Security Certificate [REDACTED_PII_1]"]
            }
          ]
        }
        ```"#;

        let res =
            apply_translation_json(fenced, &body, CvLanguage::English).expect("positional apply");
        assert_eq!(res.body.language, CvLanguage::English);
        assert_eq!(res.body.sections[0].title, "Certifications");
        match &res.body.sections[0].kind {
            SectionKind::SimpleBulletList { items } => {
                assert_eq!(items[0].text, "Network Security Certificate");
            }
            _ => panic!("expected bullet list"),
        }
    }

    #[test]
    fn branched_child_lineage_and_rekey_preserve_expected_origin_ids() {
        let root_body = SanitizedCvBody::starter_for_language(CvLanguage::English);
        // Simulate a repository branch where every child item links back via origin_item_id.
        let mut child_body = root_body.clone();
        for sec in &mut child_body.sections {
            sec.origin_item_id = Some(sec.id);
            sec.id = Uuid::new_v4();
            match &mut sec.kind {
                SectionKind::TimelineEntries { entries } => {
                    for e in entries {
                        e.origin_item_id = Some(e.id);
                        e.id = Uuid::new_v4();
                        for b in &mut e.bullets {
                            b.origin_item_id = Some(b.id);
                            b.id = Uuid::new_v4();
                        }
                    }
                }
                SectionKind::CategorizedInlineList { categories } => {
                    for c in categories {
                        c.origin_item_id = Some(c.id);
                        c.id = Uuid::new_v4();
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    for b in items {
                        b.origin_item_id = Some(b.id);
                        b.id = Uuid::new_v4();
                    }
                }
                SectionKind::Summary { .. } => {}
            }
        }

        let mut translated_src = root_body;
        translated_src.language = CvLanguage::Arabic;
        translated_src.sections[0].title = "الملخص المهني".to_string();

        let original_child_sec_id = child_body.sections[0].id;
        let original_origin_id = child_body.sections[0].origin_item_id;
        apply_translated_body_to_branched_child(&mut child_body, &translated_src);

        assert_eq!(child_body.language, CvLanguage::Arabic);
        assert_eq!(child_body.sections[0].id, original_child_sec_id);
        assert_eq!(child_body.sections[0].origin_item_id, original_origin_id);
        assert_eq!(child_body.sections[0].title, "الملخص المهني");

        // Detaching for New Master clears origin_item_id and generates fresh UUIDs.
        let detached = rekey_body_fresh(&child_body, false);
        assert_ne!(detached.sections[0].id, original_child_sec_id);
        assert!(detached.sections[0].origin_item_id.is_none());

        // Preserving origin keeps origin_item_id while generating fresh UUIDs.
        let preserved = rekey_body_fresh(&child_body, true);
        assert_ne!(preserved.sections[0].id, original_child_sec_id);
        assert_eq!(preserved.sections[0].origin_item_id, original_origin_id);
    }

    struct CaptureTranslationAi {
        captured_user_prompt: Arc<Mutex<String>>,
        reply: String,
    }

    #[async_trait]
    impl AiOrchestrator for CaptureTranslationAi {
        async fn generate_variation(
            &self,
            _: VariationRequest,
            _: ScrubbedPayload,
            _: AiEventSink,
        ) -> Result<VariationOutcome> {
            unreachable!()
        }
        async fn rewrite_bullet(
            &self,
            _: InlineRewriteRequest,
            _: ScrubbedPayload,
            _: AiEventSink,
        ) -> Result<Option<AiProposal>> {
            unreachable!()
        }
        async fn edit_cv_with_prompt(
            &self,
            _: ScopedAiEditRequest,
            _: ScrubbedPayload,
            _: AiEventSink,
        ) -> Result<VariationOutcome> {
            unreachable!()
        }
        async fn complete_structured_prompt(
            &self,
            _system_prompt: String,
            user_prompt: String,
        ) -> Result<String> {
            *self.captured_user_prompt.lock().unwrap() = user_prompt;
            Ok(self.reply.clone())
        }
        fn configure(&self, _: AiConfig) -> Result<()> {
            Ok(())
        }
        fn config(&self) -> AiConfig {
            AiConfig::default()
        }
        fn is_configured(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn translate_cv_with_ai_enforces_zero_trust_pii_scrubbing() {
        let mut doc = sample_root_document();
        doc.pii_header.full_name = "Omar Secretperson".to_string();
        doc.pii_header.email = Some("omar.secret@example.org".to_string());
        doc.pii_header.phone = Some("+966 55 999 1234".to_string());
        doc.pii_header.headline_job_title = Some("Security Engineer".to_string());

        let first_sec_id = doc.body.sections[0].id;
        let captured = Arc::new(Mutex::new(String::new()));
        let mock_ai = CaptureTranslationAi {
            captured_user_prompt: captured.clone(),
            reply: serde_json::json!({
                "translated_title": "السيرة الذاتية - الأمن السيبراني",
                "translated_headline": "مهندس أمن سيبراني",
                "sections": [{
                    "id": first_sec_id.to_string(),
                    "title": "الخبرات المهنية"
                }]
            })
            .to_string(),
        };

        let res = translate_cv_with_ai(
            &mock_ai,
            &PiiScrubber,
            &doc,
            CvLanguage::Arabic,
            Some("Keep tool names in English. Contact me at extra@example.com"),
        )
        .await
        .expect("translation succeeds");

        let sent = captured.lock().unwrap().clone();
        assert!(!sent.contains("Omar Secretperson"));
        assert!(!sent.contains("omar.secret@example.org"));
        assert!(!sent.contains("+966 55 999 1234"));
        assert!(!sent.contains("extra@example.com"));
        assert!(sent.contains("Security Engineer"));
        assert!(res.text_redactions >= 1);
        assert_eq!(res.body.language, CvLanguage::Arabic);
        assert_eq!(
            res.translated_headline.as_deref(),
            Some("مهندس أمن سيبراني")
        );
    }
}

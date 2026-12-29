//! Prompt- and image-driven CV crafting engine.
//!
//! Converts messy notes, pasted WhatsApp/chat messages, and attached photos
//! (certificates, diplomas, badges, or screenshots) into a structured
//! [`SanitizedCvBody`] using the active multimodal [`AiOrchestrator`].
//!
//! Zero-trust invariants:
//! - Outbound text prompts are scrubbed through [`PrivacyGuard`] so accidental
//!   emails, phone numbers, URLs, and IP addresses never leave the device.
//! - Only the base file name (never the full local filesystem path) is attached
//!   for image context.
//! - Personal contact details are never auto-populated into the CV body; any
//!   stray `[REDACTED_PII_N]` tokens echoed by a model are stripped cleanly.

use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use regex::Regex;
use serde::Deserialize;
use uuid::Uuid;

use crate::contracts::{
    AiOrchestrator, BulletItem, CvLanguage, CvSection, PiiContactHeader, PrivacyGuard,
    PromptImageAttachment, SanitizedCvBody, SectionKind, SkillCategoryItem, TimelineEntry,
};

/// Maximum number of photos that can be attached to a single CV craft request.
pub const MAX_CRAFT_IMAGES: usize = 8;

/// Maximum raw file size allowed for a single attached photo (10 MB).
pub const MAX_SINGLE_IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// Maximum combined raw size across all attached photos (24 MB).
pub const MAX_TOTAL_IMAGE_BYTES: usize = 24 * 1024 * 1024;

static RE_REDACTION_TOKEN: OnceLock<Regex> = OnceLock::new();

fn re_redaction_token() -> &'static Regex {
    RE_REDACTION_TOKEN
        .get_or_init(|| Regex::new(r"\[REDACTED_PII_\d+\]").expect("valid redaction token regex"))
}

/// Structured output produced when crafting a Master CV from notes and/or photos.
#[derive(Debug, Clone, PartialEq)]
pub struct CraftedCvResult {
    /// Optional concise Master CV title suggested by the model (used when the user left title blank).
    pub suggested_title: Option<String>,
    /// Optional non-PII role headline (e.g. "Cybersecurity Engineer") for the local contact header.
    pub suggested_headline: Option<String>,
    /// Parsed, normalized, fresh-UUID CV body ready to save as a Master CV.
    pub body: SanitizedCvBody,
    /// Number of stray PII matches redacted from the outbound text prompt.
    pub text_redactions: usize,
}

/// Detects supported raster image formats (`PNG`, `JPEG`, `WebP`) from raw magic bytes.
pub fn detect_image_mime_type(bytes: &[u8]) -> Option<&'static str> {
    const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() >= PNG_SIG.len() && bytes[..PNG_SIG.len()] == PNG_SIG {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

/// Formats a byte length as a compact, human-readable label (e.g., `"240 KB"`, `"1.4 MB"`).
pub fn format_attachment_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if (bytes as f64) < MB {
        format!("{:.0} KB", (bytes as f64 / KB).max(1.0))
    } else {
        format!("{:.1} MB", bytes as f64 / MB)
    }
}

/// Reads and validates a single image file from disk into a [`PromptImageAttachment`].
///
/// Validates file readability, non-empty length, per-file size limit, and magic-byte
/// format (`PNG`, `JPEG`, or `WebP`), storing only the file name (not the directory path).
pub fn load_image_attachment(path: &Path) -> Result<PromptImageAttachment> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("photo")
        .to_string();

    let meta = std::fs::metadata(path)
        .with_context(|| format!("Could not read \"{file_name}\""))?;
    if !meta.is_file() {
        bail!("\"{file_name}\" is not a file.");
    }
    let len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
    if len == 0 {
        bail!("\"{file_name}\" is empty.");
    }
    if len > MAX_SINGLE_IMAGE_BYTES {
        bail!(
            "\"{file_name}\" is too large ({}, limit {}). Resize or compress the image and try again.",
            format_attachment_size(len),
            format_attachment_size(MAX_SINGLE_IMAGE_BYTES),
        );
    }

    let bytes = std::fs::read(path)
        .with_context(|| format!("Could not read image bytes from \"{file_name}\""))?;
    if bytes.len() > MAX_SINGLE_IMAGE_BYTES {
        bail!(
            "\"{file_name}\" exceeds the {} per-image size limit.",
            format_attachment_size(MAX_SINGLE_IMAGE_BYTES),
        );
    }
    let Some(mime_type) = detect_image_mime_type(&bytes) else {
        bail!(
            "\"{file_name}\" is not a supported image. Attach PNG, JPG, or WebP photos (use Import CV for PDF or DOCX files)."
        );
    };

    Ok(PromptImageAttachment {
        file_name,
        mime_type: mime_type.to_string(),
        size_bytes: bytes.len(),
        base64_data: BASE64_STANDARD.encode(&bytes),
    })
}

/// Scrubs stray emails, phone numbers, URLs, and IP addresses from a freeform
/// user prompt (such as pasted WhatsApp chats or rough career notes) via [`PrivacyGuard`].
pub fn scrub_freeform_prompt(raw: &str, scrubber: &dyn PrivacyGuard) -> Result<(String, usize)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), 0));
    }

    let temp_body = SanitizedCvBody {
        language: CvLanguage::English,
        sections: vec![CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: "Prompt".to_string(),
            enabled: true,
            kind: SectionKind::Summary {
                text: trimmed.to_string(),
            },
        }],
    };

    let scrubbed = scrubber.scrub(&temp_body, &PiiContactHeader::default())?;
    let scrubbed_text = match scrubbed.body.sections.first().map(|s| &s.kind) {
        Some(SectionKind::Summary { text }) => text.clone(),
        _ => trimmed.to_string(),
    };
    Ok((scrubbed_text, scrubbed.redaction_count))
}

/// Builds the system and user prompts for multimodal CV crafting.
pub fn build_cv_craft_prompts(
    language: CvLanguage,
    title_hint: Option<&str>,
    scrubbed_notes: &str,
    attachment_names: &[String],
) -> (String, String) {
    let (language_directive, separator_hint, example_titles) = match language {
        CvLanguage::English => (
            "Write ALL section titles, headings, summaries, bullet points, and skill labels in crisp, concise, ATS-ready English. If any notes or certificates are in another language, translate them naturally into professional English while keeping official organization and certification names accurate.",
            ", ",
            "\"Professional summary\", \"Professional experience\", \"Education\", \"Projects\", \"Skills & others\", \"Certifications & training\", \"Honors & awards\"",
        ),
        CvLanguage::Arabic => (
            "Write ALL section titles, headings, summaries, bullet points, and skill labels in natural, executive-grade Modern Standard Arabic (العربية). Preserve established technical acronyms, programming tools, and official international certification names (such as AWS, OSCP, Rust, Python, Kubernetes, ISO 27001) cleanly alongside Arabic phrasing.",
            "، ",
            "\"الملخص المهني\", \"الخبرات المهنية\", \"التعليم\", \"المشاريع\", \"المهارات وغيرها\", \"الشهادات والتدريب\", \"الجوائز والتكريمات\"",
        ),
    };

    let system_prompt = format!(
        r#"You are VanguardCV's career architect and structured CV builder.
Your job is to craft a clean, truthful, ATS-ready CV body in strict JSON from whatever the user provides:
- Raw notes, pasted WhatsApp or chat messages, bullet dumps, or brief descriptions of experience, education, projects, and skills.
- Attached images (such as training certificates, professional certifications, university diplomas, award badges, transcripts, or screenshots of work details).

CRITICAL RULES:
1. ZERO FABRICATION: Include ONLY facts, organizations, titles, dates, projects, skills, courses, and credentials explicitly stated in the user's text or clearly readable in the attached images. Never invent employers, degrees, metrics, GPAs, or dates. If a date is unknown, use "" for `start_date` and omit `end_date`.
2. EXTRACT EVERY ATTACHED IMAGE: Inspect every attached photo carefully. Extract certificate titles, issuing organizations, completion/issue dates, credential focus, academic degrees, honors, or role details shown in the images and place them in the most appropriate CV sections (such as Certifications & training, Education, Honors & awards, or Experience).
3. CLEAN CHAT & MESSY NOTES: Strip WhatsApp timestamps, sender prefixes, greetings, emojis, typos, and conversational filler. Turn raw notes into concise, action-verb CV bullets and structured entries without changing the underlying facts.
4. ZERO-TRUST PRIVACY: Do NOT include personal contact details (full name, email, phone number, home address, personal links) or any `[REDACTED_PII_...]` placeholders anywhere in the CV sections. Contact details are edited locally in VanguardCV's Contact Header.
5. LANGUAGE: {language_directive}
6. ONLY INCLUDE GROUNDED SECTIONS: Omit sections with no supporting facts from the prompt or images. Order sections naturally for a professional CV (e.g., {example_titles}).
7. STRICT JSON ONLY: Output ONLY a single valid JSON object matching the exact schema below (no markdown fences, no commentary outside JSON).

JSON SCHEMA:
{{
  "suggested_title": "Short descriptive Master CV title (3-6 words, no personal name)",
  "suggested_headline": "Short professional role headline (2-6 words, no personal name or contact info, or null)",
  "sections": [
    {{
      "title": "Section heading",
      "kind": "summary",
      "text": "2-3 concise sentences grounded strictly in the provided details."
    }},
    {{
      "title": "Section heading",
      "kind": "timeline_entries",
      "entries": [
        {{
          "primary_heading": "Company, Organization, University, or Project name",
          "secondary_heading": "Job title, Degree, or Role (or null)",
          "start_date": "e.g. Jan 2023 (or empty string if unknown)",
          "end_date": "e.g. Dec 2024 (or null if current/single date)",
          "is_current": false,
          "bullets": ["Action-verb achievement grounded in the input"]
        }}
      ]
    }},
    {{
      "title": "Section heading",
      "kind": "categorized_inline_list",
      "categories": [
        {{
          "category_label": "Category name (e.g. Technical skills, Languages)",
          "separator": "{separator_hint}",
          "items": ["Skill 1", "Skill 2"]
        }}
      ]
    }},
    {{
      "title": "Section heading",
      "kind": "simple_bullet_list",
      "items": ["Certification Name — Issuing Organization (Year)"]
    }}
  ]
}}"#
    );

    let mut user_sections = Vec::new();
    user_sections.push(format!("Target CV Language: {}", language.display_name()));

    if let Some(hint) = title_hint.map(str::trim).filter(|s| !s.is_empty()) {
        user_sections.push(format!("User-chosen CV title: {hint}"));
    }

    if !scrubbed_notes.trim().is_empty() {
        user_sections.push(format!(
            "User notes / messages to include in the CV:\n{}",
            scrubbed_notes.trim()
        ));
    } else {
        user_sections.push(
            "User notes: (none provided — build the CV strictly from the attached photos)."
                .to_string(),
        );
    }

    if !attachment_names.is_empty() {
        let list = attachment_names
            .iter()
            .enumerate()
            .map(|(idx, name)| format!("{}. {}", idx + 1, name))
            .collect::<Vec<_>>()
            .join("\n");
        user_sections.push(format!(
            "Attached photos ({} image{} — inspect every image and integrate all relevant credentials/details into the CV):\n{list}",
            attachment_names.len(),
            if attachment_names.len() == 1 { "" } else { "s" }
        ));
    }

    user_sections.push(
        "Return ONLY the strict JSON object with `suggested_title`, `suggested_headline`, and `sections`."
            .to_string(),
    );

    (system_prompt, user_sections.join("\n\n"))
}

// ---------------------------------------------------------------------------
// Lenient Wire Deserialization & Normalization
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawCraftedCv {
    #[serde(default)]
    suggested_title: Option<String>,
    #[serde(default)]
    suggested_headline: Option<String>,
    #[serde(default)]
    sections: Vec<RawSection>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum FlexibleBullet {
    Text(String),
    Object {
        #[serde(alias = "content", alias = "value")]
        text: String,
    },
}

impl FlexibleBullet {
    fn into_text(self) -> String {
        match self {
            Self::Text(s) => s,
            Self::Object { text } => text,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawSection {
    #[serde(default)]
    title: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    entries: Vec<RawTimelineEntry>,
    #[serde(default)]
    categories: Vec<RawSkillCategory>,
    #[serde(default)]
    items: Vec<FlexibleBullet>,
}

#[derive(Debug, Deserialize)]
struct RawTimelineEntry {
    #[serde(default, alias = "organization", alias = "company", alias = "institution")]
    primary_heading: String,
    #[serde(default, alias = "role", alias = "title", alias = "degree")]
    secondary_heading: Option<String>,
    #[serde(default)]
    start_date: String,
    #[serde(default)]
    end_date: Option<String>,
    #[serde(default)]
    is_current: bool,
    #[serde(default)]
    bullets: Vec<FlexibleBullet>,
}

#[derive(Debug, Deserialize)]
struct RawSkillCategory {
    #[serde(default, alias = "label", alias = "category")]
    category_label: String,
    #[serde(default)]
    separator: String,
    #[serde(default)]
    items: Vec<String>,
}

fn clean_text(raw: &str) -> String {
    let without_tokens = re_redaction_token().replace_all(raw, "");
    let mut out = String::with_capacity(without_tokens.len());
    let mut prev_space = false;
    for ch in without_tokens.trim().chars() {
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

fn is_current_marker(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "present"
            | "current"
            | "currently"
            | "(currently)"
            | "now"
            | "ongoing"
            | "till date"
            | "to date"
    ) || matches!(
        value.trim(),
        "حالياً" | "(حالياً)" | "حتى الآن" | "الآن" | "مستمر"
    )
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

/// Parses and normalizes the model's JSON output into a [`CraftedCvResult`].
pub fn parse_crafted_cv_json(raw: &str, language: CvLanguage) -> Result<CraftedCvResult> {
    let json_slice = extract_json_object(raw)?;
    let parsed: RawCraftedCv = serde_json::from_str(json_slice)
        .context("AI returned JSON that did not match the expected CV schema")?;

    let default_sep = match language {
        CvLanguage::English => ", ",
        CvLanguage::Arabic => "، ",
    };

    let mut sections = Vec::new();
    for raw_sec in parsed.sections {
        let title = clean_text(&raw_sec.title);
        let kind_norm = raw_sec.kind.trim().to_ascii_lowercase();

        let kind = match kind_norm.as_str() {
            "summary" | "paragraph" => {
                let text = clean_text(raw_sec.text.as_deref().unwrap_or_default());
                if text.is_empty() {
                    continue;
                }
                SectionKind::Summary { text }
            }
            "timeline_entries" | "timeline" | "entries" => {
                let mut entries = Vec::new();
                for raw_entry in raw_sec.entries {
                    let primary = clean_text(&raw_entry.primary_heading);
                    let secondary = raw_entry
                        .secondary_heading
                        .as_deref()
                        .map(clean_text)
                        .filter(|s| !s.is_empty());
                    let start_date = clean_text(&raw_entry.start_date);
                    let mut is_current = raw_entry.is_current;
                    let mut end_date = raw_entry
                        .end_date
                        .as_deref()
                        .map(clean_text)
                        .filter(|s| !s.is_empty());

                    if let Some(ref end) = end_date
                        && is_current_marker(end)
                    {
                        is_current = true;
                        end_date = None;
                    }
                    if is_current {
                        end_date = None;
                    }

                    let bullets: Vec<BulletItem> = raw_entry
                        .bullets
                        .into_iter()
                        .map(|b| clean_text(&b.into_text()))
                        .filter(|text| !text.is_empty())
                        .map(BulletItem::new)
                        .collect();

                    if primary.is_empty() && secondary.is_none() && bullets.is_empty() {
                        continue;
                    }

                    let final_primary = if primary.is_empty() {
                        secondary.clone().unwrap_or_default()
                    } else {
                        primary
                    };
                    let final_secondary = if secondary.as_deref() == Some(final_primary.as_str()) {
                        None
                    } else {
                        secondary
                    };

                    entries.push(TimelineEntry {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        enabled: true,
                        primary_heading: final_primary,
                        secondary_heading: final_secondary,
                        start_date,
                        end_date,
                        is_current,
                        bullets,
                        tags: Vec::new(),
                    });
                }
                if entries.is_empty() {
                    continue;
                }
                SectionKind::TimelineEntries { entries }
            }
            "categorized_inline_list" | "skills" | "categories" => {
                let mut categories = Vec::new();
                for raw_cat in raw_sec.categories {
                    let label = clean_text(&raw_cat.category_label);
                    let items: Vec<String> = raw_cat
                        .items
                        .into_iter()
                        .map(|item| clean_text(&item))
                        .filter(|item| !item.is_empty())
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    let separator = if raw_cat.separator.is_empty() {
                        default_sep.to_string()
                    } else {
                        raw_cat.separator
                    };
                    categories.push(SkillCategoryItem {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        enabled: true,
                        category_label: if label.is_empty() {
                            match language {
                                CvLanguage::English => "Skills".to_string(),
                                CvLanguage::Arabic => "المهارات".to_string(),
                            }
                        } else {
                            label
                        },
                        separator,
                        items,
                    });
                }
                if categories.is_empty() {
                    continue;
                }
                SectionKind::CategorizedInlineList { categories }
            }
            "simple_bullet_list" | "bullet_list" | "bullets" | "list" => {
                let items: Vec<BulletItem> = raw_sec
                    .items
                    .into_iter()
                    .map(|b| clean_text(&b.into_text()))
                    .filter(|text| !text.is_empty())
                    .map(BulletItem::new)
                    .collect();
                if items.is_empty() {
                    continue;
                }
                SectionKind::SimpleBulletList { items }
            }
            _ => {
                // Graceful fallback if the model omits `kind` but populates one field.
                if let Some(text) = raw_sec.text.as_deref().map(clean_text).filter(|s| !s.is_empty())
                {
                    SectionKind::Summary { text }
                } else if !raw_sec.items.is_empty() {
                    let items: Vec<BulletItem> = raw_sec
                        .items
                        .into_iter()
                        .map(|b| clean_text(&b.into_text()))
                        .filter(|text| !text.is_empty())
                        .map(BulletItem::new)
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    SectionKind::SimpleBulletList { items }
                } else {
                    continue;
                }
            }
        };

        let fallback_title = match (&kind, language) {
            (SectionKind::Summary { .. }, CvLanguage::English) => "Professional summary",
            (SectionKind::Summary { .. }, CvLanguage::Arabic) => "الملخص المهني",
            (SectionKind::TimelineEntries { .. }, CvLanguage::English) => "Experience",
            (SectionKind::TimelineEntries { .. }, CvLanguage::Arabic) => "الخبرات المهنية",
            (SectionKind::CategorizedInlineList { .. }, CvLanguage::English) => "Skills",
            (SectionKind::CategorizedInlineList { .. }, CvLanguage::Arabic) => "المهارات",
            (SectionKind::SimpleBulletList { .. }, CvLanguage::English) => {
                "Certifications & highlights"
            }
            (SectionKind::SimpleBulletList { .. }, CvLanguage::Arabic) => "الشهادات والإنجازات",
        };

        sections.push(CvSection {
            id: Uuid::new_v4(),
            origin_item_id: None,
            title: if title.is_empty() {
                fallback_title.to_string()
            } else {
                title
            },
            enabled: true,
            kind,
        });
    }

    if sections.is_empty() {
        bail!(
            "Could not extract usable CV sections from your prompt or photos. Add more details about your roles, education, skills, or attach clearer images."
        );
    }

    let suggested_title = parsed
        .suggested_title
        .as_deref()
        .map(clean_text)
        .filter(|s| !s.is_empty());
    let suggested_headline = parsed
        .suggested_headline
        .as_deref()
        .map(clean_text)
        .filter(|s| !s.is_empty());

    Ok(CraftedCvResult {
        suggested_title,
        suggested_headline,
        body: SanitizedCvBody { language, sections },
        text_redactions: 0,
    })
}

/// Runs the full multimodal prompt-to-CV pipeline:
/// validates inputs, scrubs stray PII from text notes via [`PrivacyGuard`],
/// calls [`AiOrchestrator::complete_multimodal_structured_prompt`], and parses
/// the returned structured [`SanitizedCvBody`].
pub async fn craft_cv_from_prompt(
    ai: &dyn AiOrchestrator,
    scrubber: &dyn PrivacyGuard,
    language: CvLanguage,
    title_hint: Option<&str>,
    raw_notes: &str,
    images: Vec<PromptImageAttachment>,
) -> Result<CraftedCvResult> {
    if raw_notes.trim().is_empty() && images.is_empty() {
        bail!("Enter your career notes or attach at least one photo to craft a CV.");
    }
    if images.len() > MAX_CRAFT_IMAGES {
        bail!(
            "Too many attached photos ({}; limit is {MAX_CRAFT_IMAGES}). Remove some images and try again.",
            images.len()
        );
    }
    let total_bytes: usize = images.iter().map(|img| img.size_bytes).sum();
    if total_bytes > MAX_TOTAL_IMAGE_BYTES {
        bail!(
            "Attached photos exceed the {} combined limit ({}). Remove or resize an image and try again.",
            format_attachment_size(MAX_TOTAL_IMAGE_BYTES),
            format_attachment_size(total_bytes),
        );
    }

    let (scrubbed_notes, text_redactions) = scrub_freeform_prompt(raw_notes, scrubber)?;
    let scrubbed_title_hint = match title_hint {
        Some(hint) if !hint.trim().is_empty() => {
            let (s, _) = scrub_freeform_prompt(hint, scrubber)?;
            Some(s)
        }
        _ => None,
    };
    let attachment_names: Vec<String> = images.iter().map(|img| img.file_name.clone()).collect();
    let (system_prompt, user_prompt) = build_cv_craft_prompts(
        language,
        scrubbed_title_hint.as_deref(),
        &scrubbed_notes,
        &attachment_names,
    );

    let raw_reply = ai
        .complete_multimodal_structured_prompt(system_prompt, user_prompt, images)
        .await?;
    let mut crafted = parse_crafted_cv_json(&raw_reply, language)?;
    crafted.text_redactions = text_redactions;
    Ok(crafted)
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
    use crate::privacy::scrubber::PiiScrubber;

    #[test]
    fn detects_png_jpeg_webp_and_rejects_non_images() {
        assert_eq!(
            detect_image_mime_type(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0]),
            Some("image/png")
        );
        assert_eq!(
            detect_image_mime_type(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(
            detect_image_mime_type(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
            Some("image/webp")
        );
        assert_eq!(detect_image_mime_type(b"%PDF-1.7\n"), None);
        assert_eq!(detect_image_mime_type(b"plain text"), None);
    }

    #[test]
    fn loads_valid_image_attachment_and_rejects_invalid_or_empty_files() {
        let dir = tempfile::tempdir().expect("tempdir");

        let png_path = dir.path().join("aws-certificate.png");
        let png_bytes = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4];
        std::fs::write(&png_path, png_bytes).expect("write png");

        let loaded = load_image_attachment(&png_path).expect("load valid png");
        assert_eq!(loaded.file_name, "aws-certificate.png");
        assert_eq!(loaded.mime_type, "image/png");
        assert_eq!(loaded.size_bytes, png_bytes.len());
        assert_eq!(loaded.base64_data, BASE64_STANDARD.encode(png_bytes));

        let pdf_path = dir.path().join("resume.pdf");
        std::fs::write(&pdf_path, b"%PDF-1.7 fake").expect("write pdf");
        let err = load_image_attachment(&pdf_path).unwrap_err().to_string();
        assert!(err.contains("PNG, JPG, or WebP"), "got: {err}");

        let empty_path = dir.path().join("empty.png");
        std::fs::write(&empty_path, b"").expect("write empty");
        assert!(load_image_attachment(&empty_path).is_err());
    }

    #[test]
    fn scrubs_whatsapp_chat_pii_while_preserving_work_dates() {
        let raw = "[14/03/2025, 10:22 PM] +966 55 123 4567: Finished my SOC Analyst internship at STC (2023 - 2024). Email me at ahmed.dev@example.com or https://linkedin.com/in/ahmed";
        let (scrubbed, count) = scrub_freeform_prompt(raw, &PiiScrubber).expect("scrub");
        assert!(count >= 3, "expected >=3 redactions, got {count}");
        assert!(!scrubbed.contains("+966 55 123 4567"));
        assert!(!scrubbed.contains("ahmed.dev@example.com"));
        assert!(!scrubbed.contains("https://linkedin.com/in/ahmed"));
        assert!(scrubbed.contains("SOC Analyst"));
        assert!(scrubbed.contains("2023 - 2024"));
    }

    #[test]
    fn parses_fenced_and_flexible_cv_json_and_strips_redaction_artifacts() {
        let raw = r#"Here is your structured CV:
```json
{
  "suggested_title": "Security Analyst Master",
  "suggested_headline": "SOC & Detection Engineer",
  "sections": [
    {
      "title": "Professional summary",
      "kind": "summary",
      "text": "Security analyst specializing in SIEM engineering. Contact [REDACTED_PII_1] for info."
    },
    {
      "title": "Professional experience",
      "kind": "timeline_entries",
      "entries": [
        {
          "primary_heading": "STC Cyber Defense",
          "secondary_heading": "SOC Analyst",
          "start_date": "Jun 2024",
          "end_date": "Present",
          "is_current": false,
          "bullets": [
            "Triaged 40+ daily phishing and endpoint alerts in Splunk.",
            { "text": "Authored 12 custom Sigma detection rules." }
          ]
        }
      ]
    },
    {
      "title": "Skills",
      "kind": "categorized_inline_list",
      "categories": [
        {
          "category_label": "Security tools",
          "items": ["Splunk", "Sigma", "Wireshark"]
        }
      ]
    },
    {
      "title": "Certifications",
      "kind": "simple_bullet_list",
      "items": [
        "CompTIA Security+ — CompTIA (2025)",
        { "text": "Splunk Core Certified Power User — Splunk (2024)" }
      ]
    }
  ]
}
```"#;

        let crafted = parse_crafted_cv_json(raw, CvLanguage::English).expect("parse json");
        assert_eq!(
            crafted.suggested_title.as_deref(),
            Some("Security Analyst Master")
        );
        assert_eq!(
            crafted.suggested_headline.as_deref(),
            Some("SOC & Detection Engineer")
        );
        assert_eq!(crafted.body.language, CvLanguage::English);
        assert_eq!(crafted.body.sections.len(), 4);

        // Redaction token stripped cleanly
        match &crafted.body.sections[0].kind {
            SectionKind::Summary { text } => {
                assert!(!text.contains("[REDACTED_PII_"));
                assert!(text.contains("SIEM engineering"));
            }
            other => panic!("expected summary, got {other:?}"),
        }

        // Present normalized to is_current = true and end_date = None
        match &crafted.body.sections[1].kind {
            SectionKind::TimelineEntries { entries } => {
                assert_eq!(entries.len(), 1);
                assert!(entries[0].is_current);
                assert!(entries[0].end_date.is_none());
                assert_eq!(entries[0].bullets.len(), 2);
            }
            other => panic!("expected timeline, got {other:?}"),
        }

        // Default English separator applied
        match &crafted.body.sections[2].kind {
            SectionKind::CategorizedInlineList { categories } => {
                assert_eq!(categories[0].separator, ", ");
                assert_eq!(categories[0].items.len(), 3);
            }
            other => panic!("expected skills, got {other:?}"),
        }

        match &crafted.body.sections[3].kind {
            SectionKind::SimpleBulletList { items } => {
                assert_eq!(items.len(), 2);
                assert!(items[0].text.contains("CompTIA Security+"));
            }
            other => panic!("expected bullet list, got {other:?}"),
        }
    }

    #[test]
    fn parses_arabic_cv_with_arabic_separator_and_current_marker() {
        let raw = r#"{
            "suggested_title": "مهندس أمن سيبراني",
            "sections": [
                {
                    "title": "الخبرات المهنية",
                    "kind": "timeline_entries",
                    "entries": [{
                        "primary_heading": "شركة التقنية المتقدمة",
                        "secondary_heading": "محلل أمن معلومات",
                        "start_date": "يناير 2024",
                        "end_date": "حالياً",
                        "bullets": ["مراقبة الحوادث الأمنية وبناء قواعد SIEM."]
                    }]
                },
                {
                    "title": "المهارات",
                    "kind": "categorized_inline_list",
                    "categories": [{
                        "category_label": "المهارات التقنية",
                        "items": ["Rust", "Python", "Splunk"]
                    }]
                }
            ]
        }"#;

        let crafted = parse_crafted_cv_json(raw, CvLanguage::Arabic).expect("parse arabic");
        assert_eq!(crafted.body.language, CvLanguage::Arabic);
        assert_eq!(crafted.body.sections.len(), 2);
        match &crafted.body.sections[0].kind {
            SectionKind::TimelineEntries { entries } => {
                assert!(entries[0].is_current);
                assert!(entries[0].end_date.is_none());
            }
            _ => panic!("expected timeline"),
        }
        match &crafted.body.sections[1].kind {
            SectionKind::CategorizedInlineList { categories } => {
                assert_eq!(categories[0].separator, "، ");
            }
            _ => panic!("expected skills"),
        }
    }

    #[test]
    fn rejects_empty_or_unusable_crafted_json() {
        assert!(parse_crafted_cv_json("not json at all", CvLanguage::English).is_err());
        assert!(
            parse_crafted_cv_json(r#"{"sections":[]}"#, CvLanguage::English).is_err()
        );
    }

    struct CaptureMultimodalAi {
        captured_user_prompt: Arc<Mutex<String>>,
        captured_image_count: Arc<Mutex<usize>>,
        response: String,
    }

    #[async_trait]
    impl AiOrchestrator for CaptureMultimodalAi {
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
        async fn complete_multimodal_structured_prompt(
            &self,
            _system_prompt: String,
            user_prompt: String,
            images: Vec<PromptImageAttachment>,
        ) -> Result<String> {
            *self.captured_user_prompt.lock().unwrap() = user_prompt;
            *self.captured_image_count.lock().unwrap() = images.len();
            Ok(self.response.clone())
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
    async fn craft_cv_from_prompt_scrubs_text_and_passes_images_end_to_end() {
        let captured_prompt = Arc::new(Mutex::new(String::new()));
        let captured_count = Arc::new(Mutex::new(0usize));
        let mock_ai = CaptureMultimodalAi {
            captured_user_prompt: captured_prompt.clone(),
            captured_image_count: captured_count.clone(),
            response: r#"{
                "suggested_title": "Backend Engineer Master",
                "suggested_headline": "Rust Backend Engineer",
                "sections": [
                    {
                        "title": "Certifications & training",
                        "kind": "simple_bullet_list",
                        "items": ["AWS Certified Developer — Amazon Web Services (2025)"]
                    }
                ]
            }"#
            .to_string(),
        };

        let images = vec![PromptImageAttachment {
            file_name: "aws-cert.png".to_string(),
            mime_type: "image/png".to_string(),
            size_bytes: 128,
            base64_data: "AQID".to_string(),
        }];

        let result = craft_cv_from_prompt(
            &mock_ai,
            &PiiScrubber,
            CvLanguage::English,
            None,
            "Hey reach me at private.user@example.com or +1 555 019 9988, I completed AWS Developer.",
            images,
        )
        .await
        .expect("craft succeeds");

        assert_eq!(result.text_redactions, 2);
        assert_eq!(*captured_count.lock().unwrap(), 1);
        let sent_prompt = captured_prompt.lock().unwrap().clone();
        assert!(!sent_prompt.contains("private.user@example.com"));
        assert!(!sent_prompt.contains("+1 555 019 9988"));
        assert!(sent_prompt.contains("aws-cert.png"));
        assert_eq!(result.body.sections.len(), 1);
    }

    #[tokio::test]
    async fn craft_cv_from_prompt_allows_images_only_without_text() {
        let mock_ai = CaptureMultimodalAi {
            captured_user_prompt: Arc::new(Mutex::new(String::new())),
            captured_image_count: Arc::new(Mutex::new(0)),
            response: r#"{
                "sections": [
                    {
                        "title": "Certifications",
                        "kind": "simple_bullet_list",
                        "items": ["OSCP — OffSec (2025)"]
                    }
                ]
            }"#
            .to_string(),
        };

        let images = vec![PromptImageAttachment {
            file_name: "oscp.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            size_bytes: 256,
            base64_data: "/9j/".to_string(),
        }];

        let result = craft_cv_from_prompt(
            &mock_ai,
            &PiiScrubber,
            CvLanguage::English,
            Some("My Security Master"),
            "   ",
            images,
        )
        .await
        .expect("images-only craft succeeds");

        assert_eq!(result.body.sections.len(), 1);
    }
}

//! Shared contracts for every VanguardCV subsystem.
//!
//! **Ownership:** the Main Agent (Lead Architect & Orchestrator) exclusively
//! writes this file. Sub-agents implement against these types and traits and
//! must not modify them; request a contract change through the orchestrator.
//!
//! The contract deliberately keeps the domain model, service traits, and
//! streaming event types together so that all three workstreams (data/privacy,
//! AI/PDF, and GPUI) can be developed in parallel against a single source of
//! truth.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Identifiers & storage keys
// ---------------------------------------------------------------------------

pub type DocumentId = Uuid;
pub type ItemId = Uuid;

/// Keys used with [`CvRepository::save_setting`] / [`CvRepository::load_setting`].
pub mod settings_keys {
    /// JSON-serialized UI preferences (theme, pane widths, ...).
    pub const UI_PREFERENCES: &str = "ui.preferences";
    /// UUID of the CV marked as Default in the CV library.
    pub const DEFAULT_CV_ID: &str = "workspace.default_cv_id";
    /// Persisted per-CV Job Discovery search profiles keyed by CV source + content hash.
    pub const JOB_PROFILES_CACHE: &str = "jobs.saved_profiles_v1";
    /// Preferred ISO 3166-1 alpha-2 country code for Job Discovery searches (empty = Worldwide).
    pub const JOB_COUNTRY: &str = "jobs.country";
    /// Whether automatic background update downloads and install-on-close are enabled ("true"/"false").
    pub const AUTO_UPDATE_ENABLED: &str = "app.auto_update_enabled";
    /// Release version explicitly skipped by the user from the sidebar update notification.
    pub const SKIPPED_UPDATE_VERSION: &str = "app.skipped_update_version";
    /// Whether the user has completed or dismissed the first-run onboarding workflow ("true"/"false").
    pub const ONBOARDING_COMPLETED: &str = "app.onboarding_completed";
}

// ---------------------------------------------------------------------------
// Document language & template direction
// ---------------------------------------------------------------------------

/// Writing language and template layout direction for a CV document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CvLanguage {
    #[default]
    English,
    Arabic,
}

impl CvLanguage {
    /// Returns `true` for right-to-left templates (Arabic).
    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Arabic)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Arabic => "العربية",
        }
    }

    pub fn template_label(self) -> &'static str {
        match self {
            Self::English => "English (Classic Serif)",
            Self::Arabic => "العربية (Classic RTL)",
        }
    }


    /// Localized current-role suffix rendered in timeline date ranges.
    pub fn currently_label(self) -> &'static str {
        match self {
            Self::English => "(Currently)",
            Self::Arabic => "(حالياً)",
        }
    }

    /// Returns `true` if `ch` is in any Unicode Arabic script block
    /// (standard Arabic, Supplement, Extended-A, Presentation Forms A & B).
    pub fn is_arabic_char(ch: char) -> bool {
        let code = ch as u32;
        matches!(
            code,
            0x0600..=0x06FF
                | 0x0750..=0x077F
                | 0x08A0..=0x08FF
                | 0xFB50..=0xFDFF
                | 0xFE70..=0xFEFF
        )
    }

    /// Returns `true` if `text` contains at least one Arabic script character.
    pub fn contains_arabic(text: &str) -> bool {
        text.chars().any(Self::is_arabic_char)
    }
}

// ---------------------------------------------------------------------------
// Core domain model
// ---------------------------------------------------------------------------

/// A complete CV document: either a Root Master CV or a Child Sub-Variation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CvDocument {
    pub id: DocumentId,
    /// `None` = Root Master CV, `Some(id)` = Child Sub-Variation.
    pub parent_id: Option<DocumentId>,
    /// Tracks which revision of the parent this child branched from.
    pub parent_version_snapshot: u32,
    /// e.g. "Offensive Security Master" or "CrowdStrike - Red Team".
    pub title: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Populated on Child Sub-Variations only.
    pub job_context: Option<JobContext>,
    /// STRICTLY LOCAL. Never serialized into an AI request.
    pub pii_header: PiiContactHeader,
    /// Safe for AI once it has passed through [`PrivacyGuard`].
    pub body: SanitizedCvBody,
}

impl CvDocument {
    /// Creates a new empty Root CV.
    pub fn new_root(title: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            parent_id: None,
            parent_version_snapshot: 1,
            title: title.into(),
            version: 1,
            created_at: now,
            updated_at: now,
            job_context: None,
            pii_header: PiiContactHeader::default(),
            body: SanitizedCvBody::default(),
        }
    }

    pub fn is_root(&self) -> bool {
        self.parent_id.is_none()
    }

    pub fn is_child(&self) -> bool {
        self.parent_id.is_some()
    }
}

/// Lightweight document descriptor used by the sidebar tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CvSummary {
    pub id: DocumentId,
    pub parent_id: Option<DocumentId>,
    pub title: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub job_context: Option<JobContext>,
    /// Number of Child Sub-Variations (always `0` for children).
    pub child_count: usize,
}

impl CvSummary {
    pub fn is_root(&self) -> bool {
        self.parent_id.is_none()
    }
}

impl From<&CvDocument> for CvSummary {
    fn from(doc: &CvDocument) -> Self {
        Self {
            id: doc.id,
            parent_id: doc.parent_id,
            title: doc.title.clone(),
            version: doc.version,
            created_at: doc.created_at,
            updated_at: doc.updated_at,
            job_context: doc.job_context.clone(),
            child_count: 0,
        }
    }
}

/// Context describing a specific job application (Child Sub-Variations only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct JobContext {
    pub company_name: String,
    pub target_role: String,
    pub job_description_raw: String,
    pub application_url: Option<String>,
    pub applied_skill_ids: Vec<String>,
    pub ats_match_score: Option<u8>,
}

impl JobContext {
    pub fn label(&self) -> String {
        if self.company_name.is_empty() {
            self.target_role.clone()
        } else if self.target_role.is_empty() {
            self.company_name.clone()
        } else {
            format!("{} — {}", self.company_name, self.target_role)
        }
    }
}

// ---------------------------------------------------------------------------
// Strictly-local PII header
// ---------------------------------------------------------------------------

/// Standard contact detail fields rendered on the top header line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactFieldKey {
    Email,
    Phone,
    Location,
}

impl ContactFieldKey {
    pub const ALL: [ContactFieldKey; 3] = [
        ContactFieldKey::Email,
        ContactFieldKey::Phone,
        ContactFieldKey::Location,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Email => "Email",
            Self::Phone => "Phone",
            Self::Location => "Location",
        }
    }

    /// Deterministic stable UUID used by UI drag-and-drop slide animations.
    pub fn stable_drag_id(self) -> ItemId {
        match self {
            Self::Email => Uuid::from_u128(0x434f_4e54_4143_545f_454d_4149_4c00_0001),
            Self::Phone => Uuid::from_u128(0x434f_4e54_4143_545f_5048_4f4e_4500_0002),
            Self::Location => Uuid::from_u128(0x434f_4e54_4143_545f_4c4f_4341_5400_0003),
        }
    }

    /// Whether the field value (such as email addresses or `+966 ...` phone numbers)
    /// should be bidi-isolated as LTR when rendered inside an RTL Arabic header.
    pub fn force_ltr_in_rtl(self) -> bool {
        matches!(self, Self::Email | Self::Phone)
    }
}

pub fn default_contact_field_order() -> Vec<ContactFieldKey> {
    ContactFieldKey::ALL.to_vec()
}

/// A rendered contact item on the top personal-information header line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDisplayItem {
    pub text: String,
    pub force_ltr: bool,
}

/// Strictly-local personally identifiable information.
///
/// This type intentionally lives outside [`SanitizedCvBody`] and must never be
/// handed to the AI orchestrator. Only [`PrivacyGuard`] may read it in order to
/// build a redaction dictionary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PiiContactHeader {
    pub full_name: String,
    pub headline_job_title: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub location: Option<String>,
    /// Display order for `email`, `phone`, and `location` in the top header.
    #[serde(default = "default_contact_field_order")]
    pub contact_field_order: Vec<ContactFieldKey>,
    pub social_links: Vec<SocialLink>,
    pub custom_fields: Vec<CustomHeaderField>,
}

impl Default for PiiContactHeader {
    fn default() -> Self {
        Self {
            full_name: String::new(),
            headline_job_title: None,
            email: None,
            phone: None,
            location: None,
            contact_field_order: default_contact_field_order(),
            social_links: Vec::new(),
            custom_fields: Vec::new(),
        }
    }
}

impl PiiContactHeader {
    /// Builds editable template contact header placeholders localized for a new Master CV.
    pub fn starter_for_language(language: CvLanguage) -> Self {
        let (full_name, headline, phone, location) = match language {
            CvLanguage::English => (
                "Your Full Name",
                "Target Role / Professional Headline",
                "+1 (555) 000-0000",
                "City, Country",
            ),
            CvLanguage::Arabic => (
                "الاسم الكامل",
                "المسمى الوظيفي / التخصص المهني",
                "+966 50 000 0000",
                "المدينة، الدولة",
            ),
        };
        Self {
            full_name: full_name.to_string(),
            headline_job_title: Some(headline.to_string()),
            email: Some("name@example.com".to_string()),
            phone: Some(phone.to_string()),
            location: Some(location.to_string()),
            contact_field_order: default_contact_field_order(),
            social_links: vec![
                SocialLink {
                    id: Uuid::new_v4(),
                    platform: "LinkedIn".to_string(),
                    display_text: "linkedin.com/in/your-handle".to_string(),
                    url: "https://linkedin.com/in/your-handle".to_string(),
                    enabled: true,
                },
                SocialLink {
                    id: Uuid::new_v4(),
                    platform: "GitHub".to_string(),
                    display_text: "github.com/your-handle".to_string(),
                    url: "https://github.com/your-handle".to_string(),
                    enabled: true,
                },
            ],
            custom_fields: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.full_name.trim().is_empty()
            && self
                .headline_job_title
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
            && self.email.as_deref().unwrap_or("").trim().is_empty()
            && self.phone.as_deref().unwrap_or("").trim().is_empty()
            && self.location.as_deref().unwrap_or("").trim().is_empty()
            && self.social_links.is_empty()
            && self.custom_fields.is_empty()
    }

    /// Normalized display order for `Email`, `Phone`, and `Location`.
    /// Always contains each standard contact field exactly once.
    pub fn ordered_contact_fields(&self) -> Vec<ContactFieldKey> {
        let mut out = Vec::with_capacity(ContactFieldKey::ALL.len());
        for &field in &self.contact_field_order {
            if !out.contains(&field) {
                out.push(field);
            }
        }
        for field in ContactFieldKey::ALL {
            if !out.contains(&field) {
                out.push(field);
            }
        }
        out
    }

    /// Ensures `contact_field_order` is normalized in place before mutation.
    pub fn normalize_contact_field_order(&mut self) {
        self.contact_field_order = self.ordered_contact_fields();
    }

    /// Contact line items used in the centered PDF, DOCX, and preview headers,
    /// in user-configured display order, with bidi directionality hints.
    pub fn contact_display_items(&self) -> Vec<ContactDisplayItem> {
        let mut items = Vec::new();
        for field in self.ordered_contact_fields() {
            let value = match field {
                ContactFieldKey::Email => self.email.as_deref(),
                ContactFieldKey::Phone => self.phone.as_deref(),
                ContactFieldKey::Location => self.location.as_deref(),
            };
            if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
                items.push(ContactDisplayItem {
                    text: v.to_string(),
                    force_ltr: field.force_ltr_in_rtl(),
                });
            }
        }
        for field in self.custom_fields.iter().filter(|f| f.enabled) {
            let value = field.value.trim();
            if !value.is_empty() {
                let label = field.label.trim();
                let text = if label.is_empty() {
                    value.to_string()
                } else {
                    format!("{label}: {value}")
                };
                let force_ltr = !CvLanguage::contains_arabic(&text)
                    && (text.contains('@') || text.contains("://") || text.starts_with('+'));
                items.push(ContactDisplayItem { text, force_ltr });
            }
        }
        items
    }

    /// Contact line items used in the centered PDF header, in display order.
    pub fn contact_items(&self) -> Vec<String> {
        self.contact_display_items()
            .into_iter()
            .map(|item| item.text)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SocialLink {
    pub id: Uuid,
    /// e.g. "LinkedIn", "GitHub", "Portfolio".
    pub platform: String,
    /// e.g. "linkedin.com/in/handle".
    pub display_text: String,
    /// e.g. "https://linkedin.com/in/handle".
    pub url: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomHeaderField {
    pub id: Uuid,
    pub label: String,
    pub value: String,
    pub enabled: bool,
}

// ---------------------------------------------------------------------------
// Hierarchical CV body
// ---------------------------------------------------------------------------

/// The AI-visible CV body. Contains no contact PII by construction.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SanitizedCvBody {
    /// Document writing language and PDF/DOCX template direction.
    #[serde(default)]
    pub language: CvLanguage,
    pub sections: Vec<CvSection>,
}

impl SanitizedCvBody {
    /// Builds starter main sections and structured editable placeholders localized
    /// for a newly created Master CV so users can immediately click and edit every
    /// field directly inside the template preview.
    pub fn starter_for_language(language: CvLanguage) -> Self {
        match language {
            CvLanguage::English => Self {
                language,
                sections: vec![
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "Professional summary".to_string(),
                        enabled: true,
                        kind: SectionKind::Summary {
                            text: "Concise 2–3 sentence overview highlighting your years of experience, core domain expertise, and measurable outcomes relevant to your target role.".to_string(),
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "Professional experience".to_string(),
                        enabled: true,
                        kind: SectionKind::TimelineEntries {
                            entries: vec![TimelineEntry {
                                id: Uuid::new_v4(),
                                origin_item_id: None,
                                enabled: true,
                                primary_heading: "Organization / Company Name".to_string(),
                                secondary_heading: Some("Role / Job Title".to_string()),
                                start_date: "Jan 2023".to_string(),
                                end_date: None,
                                is_current: true,
                                bullets: vec![
                                    BulletItem::new(
                                        "Led a key project or engineering initiative, describing what you built and the measurable business impact.",
                                    ),
                                    BulletItem::new(
                                        "Improved reliability, security, or delivery speed by X% through targeted architecture and automation.",
                                    ),
                                ],
                                tags: Vec::new(),
                            }],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "Education".to_string(),
                        enabled: true,
                        kind: SectionKind::TimelineEntries {
                            entries: vec![TimelineEntry {
                                id: Uuid::new_v4(),
                                origin_item_id: None,
                                enabled: true,
                                primary_heading: "University / Institution Name".to_string(),
                                secondary_heading: Some(
                                    "Degree & Major (e.g., B.Sc. in Computer Science)".to_string(),
                                ),
                                start_date: "Sep 2018".to_string(),
                                end_date: Some("Jun 2022".to_string()),
                                is_current: false,
                                bullets: vec![BulletItem::new(
                                    "Relevant coursework, academic honors, or capstone project.",
                                )],
                                tags: Vec::new(),
                            }],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "Skills & others".to_string(),
                        enabled: true,
                        kind: SectionKind::CategorizedInlineList {
                            categories: vec![
                                SkillCategoryItem {
                                    id: Uuid::new_v4(),
                                    origin_item_id: None,
                                    enabled: true,
                                    category_label: "Technical skills".to_string(),
                                    separator: ", ".to_string(),
                                    items: vec![
                                        "Core Skill 1".to_string(),
                                        "Core Skill 2".to_string(),
                                        "Framework / Tool".to_string(),
                                        "Platform".to_string(),
                                    ],
                                },
                                SkillCategoryItem {
                                    id: Uuid::new_v4(),
                                    origin_item_id: None,
                                    enabled: true,
                                    category_label: "Languages".to_string(),
                                    separator: ", ".to_string(),
                                    items: vec![
                                        "English (Fluent)".to_string(),
                                        "Second Language".to_string(),
                                    ],
                                },
                            ],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "Certifications & awards".to_string(),
                        enabled: true,
                        kind: SectionKind::SimpleBulletList {
                            items: vec![BulletItem::new(
                                "Certification or Award Name — Issuing Organization (Year)",
                            )],
                        },
                    },
                ],
            },
            CvLanguage::Arabic => Self {
                language,
                sections: vec![
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "الملخص المهني".to_string(),
                        enabled: true,
                        kind: SectionKind::Summary {
                            text: "نبذة مهنية موجزة من جملتين إلى ثلاث جمل تسلط الضوء على سنوات الخبرة ومجالات التخصص الرئيسية وأبرز الإنجازات القابلة للقياس.".to_string(),
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "الخبرات المهنية".to_string(),
                        enabled: true,
                        kind: SectionKind::TimelineEntries {
                            entries: vec![TimelineEntry {
                                id: Uuid::new_v4(),
                                origin_item_id: None,
                                enabled: true,
                                primary_heading: "اسم الشركة أو المؤسسة".to_string(),
                                secondary_heading: Some("المسمى الوظيفي".to_string()),
                                start_date: "يناير 2023".to_string(),
                                end_date: None,
                                is_current: true,
                                bullets: vec![
                                    BulletItem::new(
                                        "قيادة مشروع رئيسي أو مبادرة تقنية مع توضيح ما تم إنجازه والأثر القابل للقياس على العمل.",
                                    ),
                                    BulletItem::new(
                                        "تحسين الكفاءة أو الأداء أو جودة الأنظمة بنسبة ملموسة من خلال التطوير والأتمتة.",
                                    ),
                                ],
                                tags: Vec::new(),
                            }],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "التعليم".to_string(),
                        enabled: true,
                        kind: SectionKind::TimelineEntries {
                            entries: vec![TimelineEntry {
                                id: Uuid::new_v4(),
                                origin_item_id: None,
                                enabled: true,
                                primary_heading: "اسم الجامعة أو المؤسسة التعليمية".to_string(),
                                secondary_heading: Some(
                                    "الدرجة العلمية والتخصص (مثال: بكالوريوس علوم الحاسب)".to_string(),
                                ),
                                start_date: "سبتمبر 2018".to_string(),
                                end_date: Some("يونيو 2022".to_string()),
                                is_current: false,
                                bullets: vec![BulletItem::new(
                                    "أبرز المقررات ذات الصلة أو مرتبة الشرف أو مشروع التخرج.",
                                )],
                                tags: Vec::new(),
                            }],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "المهارات وغيرها".to_string(),
                        enabled: true,
                        kind: SectionKind::CategorizedInlineList {
                            categories: vec![
                                SkillCategoryItem {
                                    id: Uuid::new_v4(),
                                    origin_item_id: None,
                                    enabled: true,
                                    category_label: "المهارات التقنية".to_string(),
                                    separator: "، ".to_string(),
                                    items: vec![
                                        "مهارة أساسية 1".to_string(),
                                        "مهارة أساسية 2".to_string(),
                                        "أداة أو إطار عمل".to_string(),
                                        "منصة تقنية".to_string(),
                                    ],
                                },
                                SkillCategoryItem {
                                    id: Uuid::new_v4(),
                                    origin_item_id: None,
                                    enabled: true,
                                    category_label: "اللغات".to_string(),
                                    separator: "، ".to_string(),
                                    items: vec![
                                        "العربية (اللغة الأم)".to_string(),
                                        "الإنجليزية (إجادة تامة)".to_string(),
                                    ],
                                },
                            ],
                        },
                    },
                    CvSection {
                        id: Uuid::new_v4(),
                        origin_item_id: None,
                        title: "الشهادات والجوائز".to_string(),
                        enabled: true,
                        kind: SectionKind::SimpleBulletList {
                            items: vec![BulletItem::new(
                                "اسم الشهادة المهنية أو الجائزة — الجهة المانحة (السنة)",
                            )],
                        },
                    },
                ],
            },
        }
    }

    pub fn section(&self, id: ItemId) -> Option<&CvSection> {
        self.sections.iter().find(|s| s.id == id)
    }

    /// Every bullet in the body, in document order.
    pub fn bullets(&self) -> Vec<&BulletItem> {
        let mut out = Vec::new();
        for section in &self.sections {
            match &section.kind {
                SectionKind::TimelineEntries { entries } => {
                    for entry in entries.iter().filter(|e| e.enabled) {
                        out.extend(entry.bullets.iter());
                    }
                }
                SectionKind::SimpleBulletList { items } => out.extend(items.iter()),
                SectionKind::Summary { .. } | SectionKind::CategorizedInlineList { .. } => {}
            }
        }
        out
    }

    pub fn find_bullet(&self, id: ItemId) -> Option<&BulletItem> {
        for section in &self.sections {
            match &section.kind {
                SectionKind::TimelineEntries { entries } => {
                    for entry in entries {
                        if let Some(bullet) = entry.bullets.iter().find(|b| b.id == id) {
                            return Some(bullet);
                        }
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    if let Some(bullet) = items.iter().find(|b| b.id == id) {
                        return Some(bullet);
                    }
                }
                SectionKind::Summary { .. } | SectionKind::CategorizedInlineList { .. } => {}
            }
        }
        None
    }

    pub fn find_bullet_mut(&mut self, id: ItemId) -> Option<&mut BulletItem> {
        for section in &mut self.sections {
            match &mut section.kind {
                SectionKind::TimelineEntries { entries } => {
                    for entry in &mut *entries {
                        if let Some(bullet) = entry.bullets.iter_mut().find(|b| b.id == id) {
                            return Some(bullet);
                        }
                    }
                }
                SectionKind::SimpleBulletList { items } => {
                    if let Some(bullet) = items.iter_mut().find(|b| b.id == id) {
                        return Some(bullet);
                    }
                }
                SectionKind::Summary { .. } | SectionKind::CategorizedInlineList { .. } => {}
            }
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CvSection {
    pub id: ItemId,
    /// Links this section back to the Root CV item it was cloned from.
    pub origin_item_id: Option<ItemId>,
    /// Rendered uppercase in the English PDF, e.g. "PROFESSIONAL EXPERIENCE".
    pub title: String,
    /// Can be toggled off per Child Sub-Variation.
    pub enabled: bool,
    pub kind: SectionKind,
}

impl CvSection {
    pub fn kind_name(&self) -> &'static str {
        match &self.kind {
            SectionKind::Summary { .. } => "Summary",
            SectionKind::TimelineEntries { .. } => "Timeline",
            SectionKind::CategorizedInlineList { .. } => "Skills",
            SectionKind::SimpleBulletList { .. } => "Bullet list",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SectionKind {
    /// Paragraph summary or objective.
    Summary { text: String },
    /// Chronological roles (PROFESSIONAL EXPERIENCE, EDUCATION, ...).
    TimelineEntries { entries: Vec<TimelineEntry> },
    /// Inline bold category label + separated list (SKILLS AND OTHERS).
    CategorizedInlineList { categories: Vec<SkillCategoryItem> },
    /// Flat bulleted list (HONORS AND AWARDS, TRAINING COURSES).
    SimpleBulletList { items: Vec<BulletItem> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineEntry {
    pub id: ItemId,
    pub origin_item_id: Option<ItemId>,
    pub enabled: bool,
    /// Line 1 left (or right in RTL): company / organization / university.
    pub primary_heading: String,
    /// Line 2 left (or right in RTL): job title / degree (bold).
    pub secondary_heading: Option<String>,
    /// e.g. "Apr 2020" or "أبريل 2020".
    pub start_date: String,
    /// `None` with `is_current = true` renders "(Currently)" or "(حالياً)".
    pub end_date: Option<String>,
    pub is_current: bool,
    pub bullets: Vec<BulletItem>,
    pub tags: Vec<String>,
}

impl TimelineEntry {
    pub fn new(primary_heading: impl Into<String>, start_date: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: true,
            primary_heading: primary_heading.into(),
            secondary_heading: None,
            start_date: start_date.into(),
            end_date: None,
            is_current: false,
            bullets: Vec::new(),
            tags: Vec::new(),
        }
    }

    /// Human-readable date range localized for `language`.
    pub fn date_range_for(&self, language: CvLanguage) -> String {
        let start = self.start_date.trim();
        let current = language.currently_label();
        if self.is_current {
            if start.is_empty() {
                return current.to_string();
            }
            return format!("{start} - {current}");
        }
        match self.end_date.as_deref().map(str::trim) {
            Some(end) if !end.is_empty() && !start.is_empty() => format!("{start} - {end}"),
            Some(end) if !end.is_empty() => end.to_string(),
            _ => start.to_string(),
        }
    }

    /// Human-readable date range used by the editor and the English PDF template.
    pub fn date_range(&self) -> String {
        self.date_range_for(CvLanguage::English)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillCategoryItem {
    pub id: ItemId,
    pub origin_item_id: Option<ItemId>,
    pub enabled: bool,
    /// e.g. "Soft skills", "Technical skills", "Languages".
    pub category_label: String,
    /// Default: " - " or ", ".
    pub separator: String,
    pub items: Vec<String>,
}

impl SkillCategoryItem {
    /// Joins the items with the category separator, skipping empties.
    pub fn joined_items(&self) -> String {
        self.items
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(&self.separator)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletItem {
    pub id: ItemId,
    pub origin_item_id: Option<ItemId>,
    pub enabled: bool,
    pub text: String,
}

impl BulletItem {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            origin_item_id: None,
            enabled: true,
            text: text.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Snapshots, lineage & promotion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotSummary {
    pub id: Uuid,
    pub cv_id: DocumentId,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromoteOutcome {
    /// The item id inside the parent document.
    pub parent_item_id: ItemId,
    pub parent_document_id: DocumentId,
}

// ---------------------------------------------------------------------------
// Privacy air-gap
// ---------------------------------------------------------------------------

/// Opaque proof that a payload went through [`PrivacyGuard`].
///
/// Fields are private and the only constructor is `pub(crate)`, so the AI
/// layer cannot fabricate a token by hand; it can only pass one along.
#[derive(Debug, Clone)]
pub struct ScrubbedPayloadToken {
    nonce: Uuid,
    issued_at: DateTime<Utc>,
    payload_digest: u64,
}

impl ScrubbedPayloadToken {
    /// Intended for [`PrivacyGuard`] implementations only.
    pub(crate) fn mint(payload_json: &str) -> Self {
        // FNV-1a: cheap, deterministic fingerprint to bind the token to the
        // exact serialized payload. This is an integration guard, not crypto.
        let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in payload_json.as_bytes() {
            digest ^= u64::from(*byte);
            digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self {
            nonce: Uuid::new_v4(),
            issued_at: Utc::now(),
            payload_digest: digest,
        }
    }

    pub fn nonce(&self) -> Uuid {
        self.nonce
    }

    pub fn issued_at(&self) -> DateTime<Utc> {
        self.issued_at
    }

    pub fn payload_digest(&self) -> u64 {
        self.payload_digest
    }
}

/// A body that has passed through the scrubber, plus the outbound JSON that a
/// user can audit in the "Inspect AI Payload" modal.
#[derive(Debug, Clone)]
pub struct ScrubbedPayload {
    pub body: SanitizedCvBody,
    pub json: String,
    pub token: ScrubbedPayloadToken,
    /// Number of PII matches replaced by the scrubber (for the UI badge).
    pub redaction_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PiiKind {
    FullName,
    NameToken,
    Email,
    Phone,
    SocialUrl,
    SocialHandle,
    CustomField,
    RegexEmail,
    RegexPhone,
    RegexUrl,
    IpAddress,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PiiMatch {
    pub start: usize,
    pub end: usize,
    pub token: String,
    pub kind: PiiKind,
}

// ---------------------------------------------------------------------------
// Service traits
//
// Every service is `Send + Sync` and is stored as an `Arc<dyn ...>` in
// [`Services`]. Backends may use blocking I/O internally; the integration
// layer is responsible for running them on a blocking worker when needed.
// ---------------------------------------------------------------------------

pub trait CvRepository: Send + Sync {
    fn list_roots(&self) -> Result<Vec<CvSummary>>;
    fn list_children(&self, root_id: DocumentId) -> Result<Vec<CvSummary>>;
    fn list_all(&self) -> Result<Vec<CvSummary>>;

    fn load(&self, id: DocumentId) -> Result<CvDocument>;

    fn create_root(
        &self,
        title: &str,
        pii: PiiContactHeader,
        body: SanitizedCvBody,
    ) -> Result<CvDocument>;

    /// Persists manual edits. Allowed on roots and children.
    fn save(&self, doc: &CvDocument) -> Result<()>;

    /// Deletes a document. Roots with children must fail rather than cascade.
    fn delete(&self, id: DocumentId) -> Result<()>;

    /// Deep-clones `root_id` into a new Child Sub-Variation.
    ///
    /// Every cloned section / entry / bullet / skill category must keep an
    /// `origin_item_id` pointing at the Root item it came from.
    fn branch_sub_variation(
        &self,
        root_id: DocumentId,
        title: &str,
        job_ctx: JobContext,
    ) -> Result<CvDocument>;

    /// AI-originated batch updates. MUST return an error when
    /// `doc.parent_id.is_none()` (the Root write-guard).
    fn save_ai_batch(&self, doc: &CvDocument) -> Result<()>;

    /// Push a new bullet / skill / course added in a child up to its Root CV.
    fn promote_item(&self, child_id: DocumentId, item_id: ItemId) -> Result<PromoteOutcome>;

    fn create_snapshot(&self, cv_id: DocumentId, reason: &str) -> Result<SnapshotSummary>;
    fn list_snapshots(&self, cv_id: DocumentId) -> Result<Vec<SnapshotSummary>>;
    fn restore_snapshot(&self, snapshot_id: Uuid) -> Result<CvDocument>;

    fn save_setting(&self, key: &str, value: &str) -> Result<()>;
    fn load_setting(&self, key: &str) -> Result<Option<String>>;

    /// Portable JSON export of one document (PII included; explicit user action).
    fn export_json(&self, id: DocumentId) -> Result<String>;
    fn import_json(&self, json: &str) -> Result<CvDocument>;

    /// Consistent single-file backup of the database.
    fn backup_to(&self, path: &std::path::Path) -> Result<()>;

    /// Wipes all CV documents, snapshots, and user settings, leaving an empty workspace.
    fn reset_all(&self) -> Result<()> {
        anyhow::bail!("this repository does not support factory reset")
    }
}

/// Zero-trust PII scrubber contract.
pub trait PrivacyGuard: Send + Sync {
    /// Scans `body` against a dictionary built from `pii` plus regex patterns
    /// and returns the sanitized body and the exact JSON that may be sent to
    /// the AI provider, bound to a [`ScrubbedPayloadToken`].
    fn scrub(&self, body: &SanitizedCvBody, pii: &PiiContactHeader) -> Result<ScrubbedPayload>;

    /// Read-only rendering of the outbound JSON for the payload inspector.
    fn inspect_outbound_payload(
        &self,
        body: &SanitizedCvBody,
        pii: &PiiContactHeader,
    ) -> Result<String>;

    /// Finds PII matches in arbitrary text (used by tests and the UI scanner).
    fn scan(&self, text: &str, pii: &PiiContactHeader) -> Vec<PiiMatch>;
}

/// One rasterized PDF page, row-major RGBA8.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPage {
    pub page_index: usize,
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Vec<u8>,
}

/// Identifies an atomic CV flow item inside a compiled Typst PDF layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PdfFlowItemKey {
    SectionHeader(ItemId),
    SummaryBody(ItemId),
    EntryHeader(ItemId),
    Bullet(ItemId),
    SkillCategory(ItemId),
}

/// Exact 0-based PDF page assignment for every rendered CV item, extracted
/// directly from Typst's paged layout introspector.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdfPageLayout {
    pub page_count: usize,
    pub item_pages: std::collections::HashMap<PdfFlowItemKey, usize>,
}

/// Combined rasterized preview pages and exact per-item page layout from a
/// single Typst compilation pass.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPreview {
    pub pages: Vec<RenderedPage>,
    pub layout: Option<PdfPageLayout>,
}

/// Embedded Typst compiler contract.
pub trait PdfCompiler: Send + Sync {
    /// Compiles the PII header + sanitized body into PDF bytes.
    fn compile_to_pdf(&self, pii: &PiiContactHeader, body: &SanitizedCvBody) -> Result<Vec<u8>>;

    /// Rasterizes pages for the GPUI preview viewport.
    fn render_preview_pages(
        &self,
        pii: &PiiContactHeader,
        body: &SanitizedCvBody,
        max_pages: usize,
    ) -> Result<Vec<RenderedPage>>;

    /// Compiles once to produce both rasterized preview pages and exact
    /// per-item PDF page assignments for 1-to-1 interactive editor pagination.
    fn render_preview_with_layout(
        &self,
        pii: &PiiContactHeader,
        body: &SanitizedCvBody,
        max_pages: usize,
    ) -> Result<RenderedPreview> {
        let pages = self.render_preview_pages(pii, body, max_pages)?;
        Ok(RenderedPreview {
            pages,
            layout: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Skills engine
// ---------------------------------------------------------------------------

/// Serde default for [`SkillManifest::enabled`].
fn default_skill_enabled() -> bool {
    true
}

/// A parsed `omp`-style skill manifest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub default_enabled: bool,
    /// Whether the skill is currently available to the agent. Disabled skills
    /// are still listed so they can be re-enabled, but are never included in a
    /// system prompt.
    #[serde(default = "default_skill_enabled")]
    pub enabled: bool,
    /// Free-form rule table (`[rules]` in the TOML manifest).
    #[serde(default)]
    pub rules: toml::Table,
    #[serde(default)]
    pub prompt_injection: SkillPromptInjection,
    /// Path the manifest was loaded from; not serialized.
    #[serde(skip)]
    pub source_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillPromptInjection {
    #[serde(default)]
    pub system_directives: String,
}

pub trait SkillRegistry: Send + Sync {
    fn list(&self) -> Vec<SkillManifest>;
    /// Number of currently enabled skills without requiring callers to clone every manifest.
    fn enabled_count(&self) -> usize {
        self.list().iter().filter(|s| s.enabled).count()
    }
    fn get(&self, id: &str) -> Option<SkillManifest>;
    /// Re-reads the skills directory; the watcher calls this on change.
    fn reload(&self) -> Result<Vec<SkillManifest>>;
    /// Concatenates system directives for the given skill ids.
    fn compose_system_prompt(&self, skill_ids: &[String]) -> Result<String>;
    /// `~/.config/vanguard-cv/skills` (created on demand).
    fn skills_dir(&self) -> PathBuf;

    /// Enables or disables a skill without deleting its files.
    fn set_skill_enabled(&self, _id: &str, _enabled: bool) -> Result<()> {
        anyhow::bail!("this skill registry does not support enable/disable")
    }

    /// Imports a Markdown `SKILL.md` (or TOML manifest) into the user skills
    /// directory and returns the parsed manifest.
    fn import_skill(&self, _source: &std::path::Path) -> Result<SkillManifest> {
        anyhow::bail!("this skill registry does not support importing skills")
    }

    /// Deletes a skill (both user skills and default/bundled skills).
    fn delete_skill(&self, _id: &str) -> Result<()> {
        anyhow::bail!("this skill registry does not support deleting skills")
    }

    /// Restores any previously deleted bundled default skills and returns the
    /// number of restored skill IDs.
    fn restore_bundled_skills(&self) -> Result<usize> {
        Ok(0)
    }

    /// Returns `true` when at least one bundled default skill has been deleted.
    fn has_deleted_bundled_skills(&self) -> bool {
        false
    }

    /// Deletes all custom user skills and restores every bundled default skill to enabled.
    fn reset_to_defaults(&self) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// AI orchestrator (Official OpenAI Sign in with ChatGPT + Google Gemini API)
// ---------------------------------------------------------------------------

/// Official OpenAI OIDC / OAuth 2.0 issuer for Sign in with ChatGPT.
pub const CHATGPT_AUTH_ISSUER: &str = "https://auth.openai.com";

/// Official OpenAI API v1 base URL (supports `GET /v1/models` and `POST /v1/responses`).
pub const CHATGPT_API_BASE_URL: &str = "https://api.openai.com/v1";

/// Official ChatGPT usage dashboard where users review plan and app limits.
pub const CHATGPT_USAGE_SETTINGS_URL: &str = "https://chatgpt.com/settings/usage";

/// Human-readable application name sent via `agent_name_hint` on initial registration.
pub const CHATGPT_AGENT_NAME_HINT: &str = "VanguardCV";

/// OAuth scope required for direct ChatGPT plan usage on OpenAI's Responses API.
pub const CHATGPT_PLAN_USAGE_SCOPE: &str = "chatgpt.tokens.use.direct";

/// Fallback default ChatGPT model slug used before `GET /v1/models` is fetched.
pub const DEFAULT_CHATGPT_MODEL: &str = "gpt-5";

/// Official Google Gemini Generative Language API base URL.
pub const GEMINI_API_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// Google AI Studio key management page.
pub const GEMINI_API_KEY_URL: &str = "https://aistudio.google.com/apikey";

/// Default Gemini model slug used before `GET /models` is fetched.
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-2.5-flash";

/// Active AI backend selected by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    #[default]
    ChatGpt,
    GeminiApi,
}

impl AiProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AiProviderKind::ChatGpt => "chatgpt",
            AiProviderKind::GeminiApi => "gemini",
        }
    }

    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "gemini" | "gemini_api" | "google" => AiProviderKind::GeminiApi,
            _ => AiProviderKind::ChatGpt,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AiProviderKind::ChatGpt => "ChatGPT plan",
            AiProviderKind::GeminiApi => "Google Gemini API",
        }
    }
}

/// UI-safe summary of the user's Sign in with ChatGPT authentication state.
///
/// Never carries raw access, refresh, or ID tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatGptAuthStatus {
    /// `true` when an active ChatGPT sign-in session is present.
    pub signed_in: bool,
    /// `true` when granted scopes include `chatgpt.tokens.use.direct`.
    pub plan_usage_enabled: bool,
    /// User email from the verified OIDC ID token, if present.
    pub email: Option<String>,
    /// User display name from the verified OIDC ID token, if present.
    pub name: Option<String>,
    /// Stable OpenAI account subject (`sub`) claim.
    pub subject: Option<String>,
    /// Dynamically issued OAuth client ID (`oaiapp_...`), if registered.
    pub client_id: Option<String>,
    /// Expiration timestamp of the current access token, if known.
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// `true` when a previously connected session needs reauthorization.
    pub needs_reauth: bool,
}

impl ChatGptAuthStatus {
    /// Returns `true` when VanguardCV can run AI requests using the user's ChatGPT plan.
    pub fn is_ready_for_inference(&self) -> bool {
        self.signed_in && self.plan_usage_enabled && !self.needs_reauth
    }

    /// Best human-readable account label for Settings and status banners.
    pub fn account_label(&self) -> String {
        match (
            self.name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            self.email
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        ) {
            (Some(name), Some(email)) if !name.eq_ignore_ascii_case(email) => {
                format!("{name} ({email})")
            }
            (_, Some(email)) => email.to_string(),
            (Some(name), None) => name.to_string(),
            (None, None) => "ChatGPT account".to_string(),
        }
    }
}

/// Metadata for an available AI model returned by the active provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// Model slug passed to the provider API (e.g. `"gpt-5.4"` or `"gemini-2.5-flash"`).
    pub id: String,
    /// Human-readable display name (e.g. `"GPT-5.4"` or `"Gemini 2.5 Flash"`).
    pub display_name: String,
    /// Short provider description of the model.
    pub description: String,
    /// Maximum supported input context tokens, if reported.
    pub input_token_limit: Option<u64>,
    /// Maximum supported output tokens, if reported.
    pub output_token_limit: Option<u64>,
    /// Whether the model supports reasoning/thinking mode.
    pub supports_thinking: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default)]
    pub provider: AiProviderKind,
    pub base_url: String,
    pub auth_issuer: String,
    pub model: String,
    #[serde(default = "default_gemini_base_url")]
    pub gemini_base_url: String,
    #[serde(default)]
    pub gemini_api_key: Option<String>,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    pub request_timeout_secs: u64,
}

fn default_gemini_base_url() -> String {
    GEMINI_API_BASE_URL.to_string()
}

fn default_gemini_model() -> String {
    DEFAULT_GEMINI_MODEL.to_string()
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProviderKind::ChatGpt,
            base_url: CHATGPT_API_BASE_URL.to_string(),
            auth_issuer: CHATGPT_AUTH_ISSUER.to_string(),
            model: DEFAULT_CHATGPT_MODEL.to_string(),
            gemini_base_url: GEMINI_API_BASE_URL.to_string(),
            gemini_api_key: None,
            gemini_model: DEFAULT_GEMINI_MODEL.to_string(),
            request_timeout_secs: 120,
        }
    }
}

impl AiConfig {
    pub fn active_model(&self) -> &str {
        match self.provider {
            AiProviderKind::ChatGpt => self.model.as_str(),
            AiProviderKind::GeminiApi => self.gemini_model.as_str(),
        }
    }

    pub fn is_gemini_configured(&self) -> bool {
        self.gemini_api_key
            .as_deref()
            .is_some_and(|k| !k.trim().is_empty())
            && !self.gemini_model.trim().is_empty()
    }

    pub fn is_configured(&self) -> bool {
        match self.provider {
            AiProviderKind::ChatGpt => !self.model.trim().is_empty(),
            AiProviderKind::GeminiApi => self.is_gemini_configured(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtsScore {
    pub matched_keywords: Vec<String>,
    pub missing_keywords: Vec<String>,
    pub score: u8,
}

/// Request for the full "Generate Job Variation" agent run.
#[derive(Debug, Clone)]
pub struct VariationRequest {
    /// The already-branched Child Sub-Variation being tailored.
    pub child_cv_id: DocumentId,
    pub job_context: JobContext,
    /// `omp` skill ids selected in the wizard.
    pub skill_ids: Vec<String>,
}

/// Request for the granular inline copilot.
#[derive(Debug, Clone)]
pub struct InlineRewriteRequest {
    pub cv_id: DocumentId,
    pub bullet_id: ItemId,
    /// User instruction, e.g. "make it one line and quantified".
    pub instruction: String,
    pub skill_ids: Vec<String>,
}

/// Target scope for prompt-driven AI editing across the whole CV, a single section,
/// or a single timeline entry (role / qualification).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiEditScope {
    WholeCv,
    Section {
        section_id: ItemId,
    },
    Entry {
        section_id: ItemId,
        entry_id: ItemId,
    },
}

/// Request for prompt-driven AI editing (whole CV, section, or timeline entry).
#[derive(Debug, Clone)]
pub struct ScopedAiEditRequest {
    pub cv_id: DocumentId,
    pub scope: AiEditScope,
    /// User directive, e.g. "Compress to 1 page" or "Tighten impact and metrics".
    pub instruction: String,
    pub skill_ids: Vec<String>,
}

/// A deterministic, reviewable change proposed by the AI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiProposal {
    ToggleVisibility {
        item_id: ItemId,
        enabled: bool,
        reason: String,
    },
    BulletRewrite {
        bullet_id: ItemId,
        original: String,
        proposed: String,
        rationale: String,
    },
    SummaryRewrite {
        section_id: ItemId,
        original: String,
        proposed: String,
    },
    SkillReorder {
        category_id: ItemId,
        items: Vec<String>,
    },
}

impl AiProposal {
    /// The document item this proposal mutates.
    pub fn target_item_id(&self) -> ItemId {
        match self {
            AiProposal::ToggleVisibility { item_id, .. } => *item_id,
            AiProposal::BulletRewrite { bullet_id, .. } => *bullet_id,
            AiProposal::SummaryRewrite { section_id, .. } => *section_id,
            AiProposal::SkillReorder { category_id, .. } => *category_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariationOutcome {
    pub child_cv_id: DocumentId,
    pub proposals: Vec<AiProposal>,
    pub ats_score: Option<AtsScore>,
    pub summary: String,
}

/// Streaming events emitted by the agent loop into the UI.
#[derive(Debug, Clone)]
pub enum AiEvent {
    RunStarted {
        run_id: Uuid,
    },
    Status {
        message: String,
    },
    TextDelta {
        delta: String,
    },
    ToolCall {
        name: String,
        arguments: serde_json::Value,
    },
    Proposal {
        proposal: AiProposal,
    },
    AtsScore {
        score: AtsScore,
    },
    RunCompleted {
        run_id: Uuid,
        summary: String,
    },
    RunFailed {
        run_id: Uuid,
        message: String,
    },
}

pub type AiEventSink = UnboundedSender<AiEvent>;

/// Image attachment encoded for multimodal AI prompt completion
/// (e.g., certificates, diplomas, or screenshots attached when crafting a CV).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptImageAttachment {
    /// Original file name for display and prompt context (never full local path).
    pub file_name: String,
    /// Validated MIME type (`image/png`, `image/jpeg`, `image/webp`).
    pub mime_type: String,
    /// Raw file size in bytes (for UI display and payload limits).
    pub size_bytes: usize,
    /// Standard base64-encoded image bytes.
    pub base64_data: String,
}

/// Multi-provider streaming AI orchestrator contract (Official OpenAI Sign in
/// with ChatGPT + Official Google Gemini API).
#[async_trait]
pub trait AiOrchestrator: Send + Sync {
    /// Streams a full tailoring pass against a scrubbed payload.
    ///
    /// The implementation MUST reject requests whose `payload.token` was not
    /// minted by a [`PrivacyGuard`] implementation.
    async fn generate_variation(
        &self,
        request: VariationRequest,
        payload: ScrubbedPayload,
        events: AiEventSink,
    ) -> Result<VariationOutcome>;

    /// Runs a single-bullet rewrite and emits [`AiProposal::BulletRewrite`].
    async fn rewrite_bullet(
        &self,
        request: InlineRewriteRequest,
        payload: ScrubbedPayload,
        events: AiEventSink,
    ) -> Result<Option<AiProposal>>;

    /// Runs a prompt-driven AI editing pass scoped to the whole CV, a single section,
    /// or a single timeline entry, emitting reviewable [`AiProposal`]s.
    async fn edit_cv_with_prompt(
        &self,
        request: ScopedAiEditRequest,
        payload: ScrubbedPayload,
        events: AiEventSink,
    ) -> Result<VariationOutcome>;

    /// Runs a lightweight, non-CV-mutating structured completion (e.g., PII-stripped
    /// job search profile generation) using the active AI provider and model.
    async fn complete_structured_prompt(
        &self,
        _system_prompt: String,
        _user_prompt: String,
    ) -> Result<String> {
        anyhow::bail!("Structured prompt completion is not supported by this orchestrator")
    }

    /// Runs a lightweight, non-CV-mutating structured completion with optional
    /// image attachments (e.g., crafting a new CV from notes and certificate photos).
    async fn complete_multimodal_structured_prompt(
        &self,
        system_prompt: String,
        user_prompt: String,
        images: Vec<PromptImageAttachment>,
    ) -> Result<String> {
        if images.is_empty() {
            return self
                .complete_structured_prompt(system_prompt, user_prompt)
                .await;
        }
        anyhow::bail!(
            "Multimodal prompt completion with image attachments is not supported by this orchestrator"
        )
    }

    /// Fetches available models for the currently active provider.
    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    /// Returns the current Sign in with ChatGPT session status (UI-safe, no tokens).
    fn auth_status(&self) -> ChatGptAuthStatus {
        ChatGptAuthStatus::default()
    }

    /// Launches the official Sign in with ChatGPT browser OAuth + PKCE loopback flow.
    async fn sign_in_with_chatgpt(
        &self,
        force_consent: bool,
        fresh_registration: bool,
    ) -> Result<ChatGptAuthStatus> {
        let _ = (force_consent, fresh_registration);
        anyhow::bail!("Sign in with ChatGPT is not supported by this orchestrator")
    }

    /// Revokes the active refresh token at OpenAI's OIDC revocation endpoint and
    /// clears local tokens while preserving the persistent `ext_agent_host_id`.
    async fn sign_out(&self) -> Result<Option<String>> {
        Ok(None)
    }

    fn configure(&self, config: AiConfig) -> Result<()>;
    fn config(&self) -> AiConfig;
    fn is_configured(&self) -> bool;
}

// ---------------------------------------------------------------------------
// Service registry passed to the UI
// ---------------------------------------------------------------------------

/// All backends the GPUI layer is allowed to touch. Cheap to clone.
#[derive(Clone)]
pub struct Services {
    pub repository: Arc<dyn CvRepository>,
    pub privacy: Arc<dyn PrivacyGuard>,
    pub pdf: Arc<dyn PdfCompiler>,
    pub ai: Arc<dyn AiOrchestrator>,
    pub skills: Arc<dyn SkillRegistry>,
}

impl Services {
    pub fn new(
        repository: Arc<dyn CvRepository>,
        privacy: Arc<dyn PrivacyGuard>,
        pdf: Arc<dyn PdfCompiler>,
        ai: Arc<dyn AiOrchestrator>,
        skills: Arc<dyn SkillRegistry>,
    ) -> Self {
        Self {
            repository,
            privacy,
            pdf,
            ai,
            skills,
        }
    }
}

#[cfg(test)]
mod contracts_tests {
    use super::*;

    #[test]
    fn contact_header_respects_custom_order_and_normalizes_missing_or_duplicate_keys() {
        let mut header = PiiContactHeader {
            full_name: "أحمد السالم".to_string(),
            headline_job_title: Some("مهندس برمجيات".to_string()),
            email: Some("ahmad@example.com".to_string()),
            phone: Some("+966 50 123 4567".to_string()),
            location: Some("الرياض، السعودية".to_string()),
            contact_field_order: vec![
                ContactFieldKey::Location,
                ContactFieldKey::Phone,
                ContactFieldKey::Email,
            ],
            social_links: vec![],
            custom_fields: vec![],
        };

        assert_eq!(
            header.contact_items(),
            vec![
                "الرياض، السعودية".to_string(),
                "+966 50 123 4567".to_string(),
                "ahmad@example.com".to_string(),
            ]
        );
        let display = header.contact_display_items();
        assert_eq!(display.len(), 3);
        assert!(!display[0].force_ltr);
        assert!(display[1].force_ltr);
        assert!(display[2].force_ltr);

        // Duplicates and missing keys are normalized deterministically.
        header.contact_field_order = vec![ContactFieldKey::Phone, ContactFieldKey::Phone];
        header.normalize_contact_field_order();
        assert_eq!(
            header.contact_field_order,
            vec![
                ContactFieldKey::Phone,
                ContactFieldKey::Email,
                ContactFieldKey::Location,
            ]
        );
    }

    #[test]
    fn v004_json_without_language_or_contact_order_deserializes_with_defaults() {
        let legacy_header_json = r#"{
            "full_name": "Jordan Blake",
            "headline_job_title": "Security Engineer",
            "email": "jordan@example.com",
            "phone": "+1 555 0100",
            "location": "Berlin, Germany",
            "social_links": [],
            "custom_fields": []
        }"#;
        let header: PiiContactHeader =
            serde_json::from_str(legacy_header_json).expect("legacy PiiContactHeader");
        assert_eq!(
            header.ordered_contact_fields(),
            default_contact_field_order()
        );
        assert_eq!(
            header.contact_items(),
            vec![
                "jordan@example.com".to_string(),
                "+1 555 0100".to_string(),
                "Berlin, Germany".to_string(),
            ]
        );

        let legacy_body_json = r#"{"sections": []}"#;
        let body: SanitizedCvBody =
            serde_json::from_str(legacy_body_json).expect("legacy SanitizedCvBody");
        assert_eq!(body.language, CvLanguage::English);
        assert!(!body.language.is_rtl());
    }

    #[test]
    fn starter_master_templates_populate_main_sections_and_placeholders_in_both_languages() {
        for lang in [CvLanguage::English, CvLanguage::Arabic] {
            let pii = PiiContactHeader::starter_for_language(lang);
            assert!(!pii.is_empty());
            assert!(!pii.full_name.trim().is_empty());
            assert!(
                pii.headline_job_title
                    .as_deref()
                    .is_some_and(|h| !h.is_empty())
            );
            assert_eq!(pii.contact_items().len(), 3);
            assert_eq!(pii.social_links.len(), 2);

            let body = SanitizedCvBody::starter_for_language(lang);
            assert_eq!(body.language, lang);
            assert_eq!(body.sections.len(), 5);
            assert!(
                body.sections
                    .iter()
                    .all(|s| s.enabled && !s.title.trim().is_empty())
            );
            assert!(!body.bullets().is_empty());
            if lang == CvLanguage::Arabic {
                assert!(CvLanguage::contains_arabic(&pii.full_name));
                assert!(
                    body.sections
                        .iter()
                        .all(|s| CvLanguage::contains_arabic(&s.title))
                );
            }
        }
    }
}

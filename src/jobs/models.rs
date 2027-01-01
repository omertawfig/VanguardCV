//! Domain models for the Job Discovery tab (closed-loop CV-to-Job workflow).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::contracts::DocumentId;

/// Default number of job postings requested per page.
pub const DEFAULT_PAGE_SIZE: usize = 10;
/// Hard ceiling on job postings per page to avoid hammering upstream APIs or the user's UI.
pub const MAX_PAGE_SIZE: usize = 20;
/// Hard ceiling on navigable page depth (`MAX_PAGE_NUMBER * MAX_PAGE_SIZE` = 200 max offset).
pub const MAX_PAGE_NUMBER: usize = 10;

/// Supported country option for Job Discovery filtering (Freehire API `countries`,
/// LinkedIn `location`, and regional Indeed host + `l`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountryOption {
    /// Lowercase ISO 3166-1 alpha-2 code (used by Freehire `countries=<code>`).
    pub code: &'static str,
    /// Human-readable country name (used in the UI dropdown and LinkedIn/Indeed location fields).
    pub name: &'static str,
    /// Regional Indeed hostname (`"www.indeed.com"` for US / fallback countries).
    pub indeed_host: &'static str,
}

/// Curated alphabetical catalog of hiring countries supported across Freehire,
/// LinkedIn, and Indeed.
pub const JOB_COUNTRIES: &[CountryOption] = &[
    CountryOption {
        code: "ar",
        name: "Argentina",
        indeed_host: "ar.indeed.com",
    },
    CountryOption {
        code: "au",
        name: "Australia",
        indeed_host: "au.indeed.com",
    },
    CountryOption {
        code: "at",
        name: "Austria",
        indeed_host: "at.indeed.com",
    },
    CountryOption {
        code: "bh",
        name: "Bahrain",
        indeed_host: "bh.indeed.com",
    },
    CountryOption {
        code: "be",
        name: "Belgium",
        indeed_host: "be.indeed.com",
    },
    CountryOption {
        code: "br",
        name: "Brazil",
        indeed_host: "br.indeed.com",
    },
    CountryOption {
        code: "ca",
        name: "Canada",
        indeed_host: "ca.indeed.com",
    },
    CountryOption {
        code: "cz",
        name: "Czechia",
        indeed_host: "cz.indeed.com",
    },
    CountryOption {
        code: "dk",
        name: "Denmark",
        indeed_host: "dk.indeed.com",
    },
    CountryOption {
        code: "eg",
        name: "Egypt",
        indeed_host: "eg.indeed.com",
    },
    CountryOption {
        code: "fi",
        name: "Finland",
        indeed_host: "fi.indeed.com",
    },
    CountryOption {
        code: "fr",
        name: "France",
        indeed_host: "fr.indeed.com",
    },
    CountryOption {
        code: "de",
        name: "Germany",
        indeed_host: "de.indeed.com",
    },
    CountryOption {
        code: "gr",
        name: "Greece",
        indeed_host: "gr.indeed.com",
    },
    CountryOption {
        code: "hk",
        name: "Hong Kong",
        indeed_host: "hk.indeed.com",
    },
    CountryOption {
        code: "in",
        name: "India",
        indeed_host: "in.indeed.com",
    },
    CountryOption {
        code: "id",
        name: "Indonesia",
        indeed_host: "id.indeed.com",
    },
    CountryOption {
        code: "ie",
        name: "Ireland",
        indeed_host: "ie.indeed.com",
    },
    CountryOption {
        code: "il",
        name: "Israel",
        indeed_host: "il.indeed.com",
    },
    CountryOption {
        code: "it",
        name: "Italy",
        indeed_host: "it.indeed.com",
    },
    CountryOption {
        code: "jp",
        name: "Japan",
        indeed_host: "jp.indeed.com",
    },
    CountryOption {
        code: "jo",
        name: "Jordan",
        indeed_host: "www.indeed.com",
    },
    CountryOption {
        code: "kw",
        name: "Kuwait",
        indeed_host: "kw.indeed.com",
    },
    CountryOption {
        code: "my",
        name: "Malaysia",
        indeed_host: "my.indeed.com",
    },
    CountryOption {
        code: "mx",
        name: "Mexico",
        indeed_host: "mx.indeed.com",
    },
    CountryOption {
        code: "ma",
        name: "Morocco",
        indeed_host: "ma.indeed.com",
    },
    CountryOption {
        code: "nl",
        name: "Netherlands",
        indeed_host: "nl.indeed.com",
    },
    CountryOption {
        code: "nz",
        name: "New Zealand",
        indeed_host: "nz.indeed.com",
    },
    CountryOption {
        code: "no",
        name: "Norway",
        indeed_host: "no.indeed.com",
    },
    CountryOption {
        code: "om",
        name: "Oman",
        indeed_host: "om.indeed.com",
    },
    CountryOption {
        code: "pl",
        name: "Poland",
        indeed_host: "pl.indeed.com",
    },
    CountryOption {
        code: "pt",
        name: "Portugal",
        indeed_host: "pt.indeed.com",
    },
    CountryOption {
        code: "qa",
        name: "Qatar",
        indeed_host: "qa.indeed.com",
    },
    CountryOption {
        code: "ro",
        name: "Romania",
        indeed_host: "ro.indeed.com",
    },
    CountryOption {
        code: "sa",
        name: "Saudi Arabia",
        indeed_host: "sa.indeed.com",
    },
    CountryOption {
        code: "sg",
        name: "Singapore",
        indeed_host: "sg.indeed.com",
    },
    CountryOption {
        code: "za",
        name: "South Africa",
        indeed_host: "za.indeed.com",
    },
    CountryOption {
        code: "kr",
        name: "South Korea",
        indeed_host: "kr.indeed.com",
    },
    CountryOption {
        code: "es",
        name: "Spain",
        indeed_host: "es.indeed.com",
    },
    CountryOption {
        code: "se",
        name: "Sweden",
        indeed_host: "se.indeed.com",
    },
    CountryOption {
        code: "ch",
        name: "Switzerland",
        indeed_host: "ch.indeed.com",
    },
    CountryOption {
        code: "tr",
        name: "Turkey",
        indeed_host: "tr.indeed.com",
    },
    CountryOption {
        code: "ae",
        name: "United Arab Emirates",
        indeed_host: "ae.indeed.com",
    },
    CountryOption {
        code: "gb",
        name: "United Kingdom",
        indeed_host: "uk.indeed.com",
    },
    CountryOption {
        code: "us",
        name: "United States",
        indeed_host: "www.indeed.com",
    },
];

/// Looks up a country metadata entry by ISO 3166-1 alpha-2 code (case-insensitive).
pub fn find_country_by_code(code: &str) -> Option<&'static CountryOption> {
    let clean = code.trim();
    if clean.is_empty() {
        return None;
    }
    JOB_COUNTRIES
        .iter()
        .find(|c| c.code.eq_ignore_ascii_case(clean))
}

/// Validates and normalizes an ISO 3166-1 alpha-2 country code against [`JOB_COUNTRIES`].
pub fn normalize_country_code(raw: &str) -> Option<String> {
    find_country_by_code(raw).map(|c| c.code.to_string())
}

/// Which saved CV(s) the Job Discovery tab bases its search profiles on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CvSearchSource {
    /// Analyze a single saved CV (Master or Variation).
    Single(DocumentId),
    /// Synthesize broader search profiles across all saved CVs.
    AllCvs,
}

impl CvSearchSource {
    pub fn cache_key_prefix(&self) -> String {
        match self {
            CvSearchSource::Single(id) => format!("cv:{id}"),
            CvSearchSource::AllCvs => "all_cvs".to_string(),
        }
    }
}

/// Persisted per-CV search profile record stored in SQLite `settings` so
/// restarting the app reuses extracted keywords with 0 AI calls until the CV changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedProfileEntry {
    pub content_hash: String,
    pub profiles: Vec<SearchProfile>,
    #[serde(default)]
    pub used_fallback: bool,
}

/// A concise, realistic search profile generated from a scrubbed CV (or tweaked
/// manually by the user).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchProfile {
    pub id: String,
    /// Category label such as `"Primary Role"`, `"Adjacent Role"`, or `"Niche / Stack"`.
    pub label: String,
    /// Short, realistic target job title (e.g. `"Senior Security Engineer"`).
    pub title: String,
    /// 2–4 high-signal keywords/skills associated with this role.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Whether this profile is currently included in live job searches.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Individual keywords toggled off by the user without re-running AI.
    #[serde(default)]
    pub disabled_keywords: HashSet<String>,
}

fn default_true() -> bool {
    true
}

fn sanitize_query_term(term: &str) -> String {
    term.replace(['"', '\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl SearchProfile {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        title: impl Into<String>,
        keywords: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            title: title.into(),
            keywords,
            enabled: true,
            disabled_keywords: HashSet::new(),
        }
    }

    /// Returns currently enabled keywords for this profile.
    pub fn active_keywords(&self) -> Vec<&str> {
        self.keywords
            .iter()
            .filter(|kw| !self.disabled_keywords.contains(kw.as_str()))
            .map(String::as_str)
            .collect()
    }

    /// Returns enabled keywords not already verbatim inside the role title (capped at `max`).
    pub fn distinct_active_keywords(&self, max: usize) -> Vec<String> {
        let title_lower = self.title.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for kw in self.active_keywords() {
            let clean = sanitize_query_term(kw);
            if clean.is_empty() {
                continue;
            }
            if title_lower.contains(&clean.to_ascii_lowercase()) {
                continue;
            }
            out.push(clean);
            if out.len() >= max {
                break;
            }
        }
        out
    }

    /// Builds a Freehire OpenAPI 3.0.3 `title:` clause for this profile
    /// (e.g., `title:"Security Researcher"` or `title:Pentester`).
    ///
    /// Using `title:` keeps Freehire matches focused on real role titles rather than
    /// noisy description mentions and lets up to 5 profiles combine with `OR` in one request.
    pub fn to_freehire_title_clause(&self) -> Option<String> {
        let title_clean = sanitize_query_term(&self.title);
        if title_clean.is_empty() {
            return None;
        }
        if title_clean.contains(' ') {
            Some(format!("title:\"{title_clean}\""))
        } else {
            Some(format!("title:{title_clean}"))
        }
    }

    /// Builds a broader fallback query using only the role title.
    pub fn broad_title_query(&self) -> String {
        sanitize_query_term(&self.title)
    }

    /// Builds a LinkedIn-optimized Boolean search query:
    /// `"Role Title" AND (Skill1 OR Skill2)`.
    pub fn to_linkedin_query(&self) -> String {
        let title = sanitize_query_term(&self.title);
        let kws = self.distinct_active_keywords(2);
        let kw_expr = if kws.is_empty() {
            String::new()
        } else if kws.len() == 1 {
            format_boolean_term(&kws[0])
        } else {
            let joined = kws
                .iter()
                .map(|k| format_boolean_term(k))
                .collect::<Vec<_>>()
                .join(" OR ");
            format!("({joined})")
        };

        match (title.is_empty(), kw_expr.is_empty()) {
            (false, false) => format!("{} AND {kw_expr}", format_boolean_term(&title)),
            (false, true) => format_boolean_term(&title),
            (true, false) => kw_expr,
            (true, true) => String::new(),
        }
    }

    /// Builds an Indeed-optimized Boolean search query with explicit `AND`:
    /// `"Role Title" AND (Skill1 OR Skill2)`.
    pub fn to_indeed_query(&self) -> String {
        let title = sanitize_query_term(&self.title);
        let kws = self.distinct_active_keywords(2);
        let kw_expr = if kws.is_empty() {
            String::new()
        } else if kws.len() == 1 {
            format_boolean_term(&kws[0])
        } else {
            let joined = kws
                .iter()
                .map(|k| format_boolean_term(k))
                .collect::<Vec<_>>()
                .join(" OR ");
            format!("({joined})")
        };

        match (title.is_empty(), kw_expr.is_empty()) {
            (false, false) => format!("{} AND {kw_expr}", format_boolean_term(&title)),
            (false, true) => format_boolean_term(&title),
            (true, false) => kw_expr,
            (true, true) => String::new(),
        }
    }
}

pub(crate) fn format_boolean_term(term: &str) -> String {
    let clean = sanitize_query_term(term);
    if clean.contains(' ') {
        format!("\"{clean}\"")
    } else {
        clean
    }
}

/// User-controlled search filters and pagination state that can be adjusted
/// without re-running AI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobFilters {
    pub remote_only: bool,
    /// Optional lowercase ISO 3166-1 alpha-2 country code (`None` = All locations / Worldwide).
    pub country: Option<String>,
    /// Freshness window in days (`None` = any time, `Some(1 | 7 | 14 | 30)`).
    /// Defaults to `Some(1)` (last 24 hours).
    pub posted_within_days: Option<u32>,
    /// Optional manual query override entered by the user.
    pub manual_query: String,
    /// 1-indexed page number (`1..=MAX_PAGE_NUMBER`).
    pub page: usize,
    /// Number of postings to fetch per page (`5..=MAX_PAGE_SIZE`).
    pub page_size: usize,
}

impl Default for JobFilters {
    fn default() -> Self {
        Self {
            remote_only: false,
            country: None,
            posted_within_days: Some(1),
            manual_query: String::new(),
            page: 1,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

impl JobFilters {
    pub fn clamped_page(&self) -> usize {
        self.page.clamp(1, MAX_PAGE_NUMBER)
    }

    pub fn clamped_page_size(&self) -> usize {
        self.page_size.clamp(5, MAX_PAGE_SIZE)
    }

    pub fn offset(&self) -> usize {
        (self.clamped_page() - 1) * self.clamped_page_size()
    }

    pub fn selected_country(&self) -> Option<&'static CountryOption> {
        self.country.as_deref().and_then(find_country_by_code)
    }

    pub fn cache_signature(&self, profiles: &[SearchProfile]) -> String {
        let manual = self.manual_query.trim().to_ascii_lowercase();
        let active_queries: Vec<String> = if !manual.is_empty() {
            vec![format!("manual:{manual}")]
        } else {
            profiles
                .iter()
                .filter(|p| p.enabled)
                .map(|p| {
                    let kws = p.distinct_active_keywords(2).join(",").to_ascii_lowercase();
                    format!("{}[{kws}]", p.title.trim().to_ascii_lowercase())
                })
                .filter(|q| !q.is_empty())
                .collect()
        };
        format!(
            "remote={};country={};days={};page={};size={};q={}",
            self.remote_only,
            self.country
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| "all".to_string()),
            self.posted_within_days
                .map(|d| d.to_string())
                .unwrap_or_else(|| "any".to_string()),
            self.clamped_page(),
            self.clamped_page_size(),
            active_queries.join("|")
        )
    }
}

/// Normalized, UI-ready job posting returned by a [`crate::jobs::provider::JobProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobListing {
    pub public_slug: String,
    pub title: String,
    pub company: String,
    pub location: String,
    pub work_mode: Option<String>,
    pub salary_display: Option<String>,
    pub seniority: Option<String>,
    pub employment_type: Option<String>,
    pub skills: Vec<String>,
    /// Concise plain-text summary shown on the discovery card.
    pub preview: String,
    /// Full Markdown job description passed directly to CV tailoring on 1 click.
    pub description_markdown: String,
    /// Employer's direct application URL (falls back to posting page when unavailable).
    pub apply_url: String,
    /// Canonical listing URL (`https://freehire.me/jobs/{public_slug}`).
    pub freehire_url: String,
    pub posted_at: Option<String>,
    /// Verified age in whole days (from `reality.age_days` or `created_at` / `posted_at`).
    pub age_days: Option<i64>,
    /// Unix timestamp (seconds) used for deterministic newest-first sorting within a day.
    pub sort_timestamp: Option<i64>,
    pub age_label: Option<String>,
    pub source: Option<String>,
    /// Name of the search profile that surfaced this opportunity.
    pub matched_profile: Option<String>,
}

impl JobListing {
    /// Returns the direct employer / original posting URL when the API returned
    /// a valid `http(s)` URL outside Freehire/Openhire; returns `None` when the
    /// listing only points back to Freehire.
    pub fn direct_employer_url(&self) -> Option<&str> {
        let candidate = self.apply_url.trim();
        if is_valid_http_url(candidate) && !is_freehire_host(candidate) {
            Some(candidate)
        } else {
            None
        }
    }

    /// Returns a clean display hostname (e.g. `"jobs.lever.co"`) for the direct
    /// employer application URL, stripping a leading `"www."`.
    pub fn employer_apply_host(&self) -> Option<String> {
        let raw = self.direct_employer_url()?;
        let parsed = url::Url::parse(raw).ok()?;
        let host = parsed.host_str()?;
        Some(host.strip_prefix("www.").unwrap_or(host).to_string())
    }
}

/// Returns `true` when `raw` is a valid `http://` or `https://` URL with a host.
pub fn is_valid_http_url(raw: &str) -> bool {
    url::Url::parse(raw.trim()).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty())
    })
}

/// Returns `true` when `raw` resolves to `freehire.me` or `openhire.me` (or a subdomain).
pub fn is_freehire_host(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    h == "freehire.me"
        || h.ends_with(".freehire.me")
        || h == "openhire.me"
        || h.ends_with(".openhire.me")
}

/// Structured block parsed from a job posting's Markdown/HTML description for
/// clear native rendering inside the in-app posting viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobDescriptionBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
        bold_ranges: Vec<std::ops::Range<usize>>,
    },
    Bullet {
        text: String,
        bold_ranges: Vec<std::ops::Range<usize>>,
        ordered_prefix: Option<String>,
    },
    Divider,
}

impl JobDescriptionBlock {
    /// Builds a plain paragraph block (detecting any concise colon lead-in).
    pub fn paragraph(text: impl Into<String>) -> Self {
        let text = text.into();
        let bold_ranges = detect_colon_lead_in(&text).into_iter().collect();
        Self::Paragraph { text, bold_ranges }
    }
}

/// Unescapes common Markdown backslash punctuation (e.g. `\-`, `\*`, `\.`,
/// `\+`, `\_`, `\[`) while preserving normal backslashes.
pub fn unescape_markdown_punctuation(input: &str) -> String {
    if !input.contains('\\') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&next) = chars.peek()
            && matches!(
                next,
                '-' | '*'
                    | '_'
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '#'
                    | '+'
                    | '.'
                    | '!'
                    | '&'
                    | '>'
                    | '<'
                    | '|'
                    | '~'
                    | '`'
                    | '\\'
            )
        {
            out.push(next);
            chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

/// Parses a job posting description (Markdown and/or lightweight HTML) into
/// clean, display-ready [`JobDescriptionBlock`] items free of raw syntax noise.
pub fn parse_job_description(raw: &str) -> Vec<JobDescriptionBlock> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let normalized = preprocess_html_and_entities(trimmed);
    let expanded = expand_escaped_and_inline_bullets(&normalized);
    let mut blocks: Vec<JobDescriptionBlock> = Vec::new();
    let mut para_lines: Vec<String> = Vec::new();

    let flush_paragraph = |lines: &mut Vec<String>, out: &mut Vec<JobDescriptionBlock>| {
        if lines.is_empty() {
            return;
        }
        let joined = lines.join(" ");
        let (text, mut bold_ranges) = clean_inline_markdown_with_bold(&joined);
        if !text.is_empty() {
            if bold_ranges.is_empty()
                && let Some(lead) = detect_colon_lead_in(&text)
            {
                bold_ranges.push(lead);
            }
            out.push(JobDescriptionBlock::Paragraph { text, bold_ranges });
        }
        lines.clear();
    };

    for raw_line in expanded.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_paragraph(&mut para_lines, &mut blocks);
            continue;
        }

        // Horizontal rule
        if is_markdown_divider(line) {
            flush_paragraph(&mut para_lines, &mut blocks);
            if !matches!(blocks.last(), Some(JobDescriptionBlock::Divider)) && !blocks.is_empty() {
                blocks.push(JobDescriptionBlock::Divider);
            }
            continue;
        }

        // Markdown ATX heading (`#`, `##`, `###`, ...)
        if let Some((level, heading_text)) = parse_atx_heading(line) {
            flush_paragraph(&mut para_lines, &mut blocks);
            let clean = clean_inline_markdown(heading_text)
                .trim_end_matches(':')
                .trim()
                .to_string();
            if !clean.is_empty() {
                push_heading_dedup(&mut blocks, level, clean);
            }
            continue;
        }

        // Unordered bullet (`- `, `* `, `+ `, `• `, `◦ `, `▪ `, `\- `, `\* `, `\+ `)
        if let Some(bullet_body) = strip_unordered_bullet(line) {
            flush_paragraph(&mut para_lines, &mut blocks);
            let (text, mut bold_ranges) = clean_inline_markdown_with_bold(bullet_body);
            if !text.is_empty() {
                if bold_ranges.is_empty()
                    && let Some(lead) = detect_colon_lead_in(&text)
                {
                    bold_ranges.push(lead);
                }
                blocks.push(JobDescriptionBlock::Bullet {
                    text,
                    bold_ranges,
                    ordered_prefix: None,
                });
            }
            continue;
        }

        // Ordered list item (`1. `, `2) `, `1\. `, `2\) `)
        if let Some((prefix, item_body)) = strip_ordered_bullet(line) {
            flush_paragraph(&mut para_lines, &mut blocks);
            let (text, mut bold_ranges) = clean_inline_markdown_with_bold(item_body);
            if !text.is_empty() {
                if bold_ranges.is_empty()
                    && let Some(lead) = detect_colon_lead_in(&text)
                {
                    bold_ranges.push(lead);
                }
                blocks.push(JobDescriptionBlock::Bullet {
                    text,
                    bold_ranges,
                    ordered_prefix: Some(prefix),
                });
            }
            continue;
        }

        // Standalone bold section heading (e.g. `**Responsibilities:**` or `**About the role**`)
        if let Some(bold_heading) = extract_standalone_bold_heading(line) {
            flush_paragraph(&mut para_lines, &mut blocks);
            push_heading_dedup(&mut blocks, 3, bold_heading);
            continue;
        }

        // Short plain-text section label ending in `:` (e.g. `Requirements:`, `What you'll do:`)
        if para_lines.is_empty() && is_plain_section_label(line) {
            let clean = clean_inline_markdown(line)
                .trim_end_matches(':')
                .trim()
                .to_string();
            if !clean.is_empty() {
                push_heading_dedup(&mut blocks, 3, clean);
                continue;
            }
        }

        let body = line.trim_start_matches('>').trim();
        if !body.is_empty() {
            para_lines.push(body.to_string());
        }
    }

    flush_paragraph(&mut para_lines, &mut blocks);
    if matches!(blocks.last(), Some(JobDescriptionBlock::Divider)) {
        blocks.pop();
    }
    blocks
}

fn push_heading_dedup(blocks: &mut Vec<JobDescriptionBlock>, level: u8, text: String) {
    if let Some(JobDescriptionBlock::Heading {
        text: prev_text, ..
    }) = blocks.last()
        && prev_text.eq_ignore_ascii_case(&text)
    {
        return;
    }
    blocks.push(JobDescriptionBlock::Heading { level, text });
}

/// Normalizes Turndown / HTML-to-Markdown escaped list prefixes (`\- `, `\* `,
/// `\+ `, `1\. `) and splits inline escaped or symbol bullet runs that were
/// collapsed onto a single paragraph line by upstream job aggregators.
fn expand_escaped_and_inline_bullets(input: &str) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    for raw_line in input.lines() {
        let mut line = raw_line.trim().to_string();
        if line.is_empty() {
            out_lines.push(String::new());
            continue;
        }

        // Normalize leading escaped bullet markers (`\- `, `\* `, `\+ `)
        for (escaped, canonical) in [("\\- ", "- "), ("\\* ", "- "), ("\\+ ", "- ")] {
            if let Some(rest) = line.strip_prefix(escaped) {
                line = format!("{canonical}{}", rest.trim_start());
                break;
            }
        }

        // Normalize leading escaped ordered markers (`1\. `, `2\) `)
        let digits_len = line.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=2).contains(&digits_len) {
            let after = &line[digits_len..];
            if let Some(rest) = after
                .strip_prefix("\\. ")
                .or_else(|| after.strip_prefix("\\) "))
            {
                line = format!("{}. {}", &line[..digits_len], rest.trim_start());
            }
        }

        // Split inline escaped bullets (` \- `, ` \* `, ` \+ `) into separate list lines.
        // Backslash-escaped dash/star/plus surrounded by whitespace does not occur in
        // normal prose and reliably marks collapsed Markdown bullets from ATS feeds.
        let mut split_buf = line
            .replace(" \\- ", "\n- ")
            .replace(" \\* ", "\n- ")
            .replace(" \\+ ", "\n- ");

        // Split inline Unicode bullets (` • `, ` ▪ `, ` ◦ `, ` ● `) when the line
        // already starts with a bullet or contains multiple inline bullets.
        for sym in [" • ", " ▪ ", " ◦ ", " ● "] {
            if split_buf.contains(sym) {
                let starts_like_bullet = strip_unordered_bullet(split_buf.trim()).is_some();
                let count = split_buf.matches(sym).count();
                if starts_like_bullet || count >= 2 {
                    split_buf = split_buf.replace(sym, "\n- ");
                }
            }
        }

        for part in split_buf.lines() {
            out_lines.push(part.trim().to_string());
        }
    }
    out_lines.join("\n")
}

fn preprocess_html_and_entities(raw: &str) -> String {
    let mut s = raw.replace("\r\n", "\n").replace('\r', "\n");

    // Convert lightweight HTML tags into Markdown equivalents when present.
    if s.contains('<') && s.contains('>') {
        let replacements = [
            ("<br>", "\n"),
            ("<br/>", "\n"),
            ("<br />", "\n"),
            ("<BR>", "\n"),
            ("<BR/>", "\n"),
            ("<BR />", "\n"),
            ("<strong>", "**"),
            ("</strong>", "**"),
            ("<STRONG>", "**"),
            ("</STRONG>", "**"),
            ("<b>", "**"),
            ("</b>", "**"),
            ("<B>", "**"),
            ("</B>", "**"),
            ("</p>", "\n\n"),
            ("</P>", "\n\n"),
            ("</div>", "\n"),
            ("</DIV>", "\n"),
            ("<h1>", "\n# "),
            ("<H1>", "\n# "),
            ("</h1>", "\n\n"),
            ("</H1>", "\n\n"),
            ("<h2>", "\n## "),
            ("<H2>", "\n## "),
            ("</h2>", "\n\n"),
            ("</H2>", "\n\n"),
            ("<h3>", "\n### "),
            ("<H3>", "\n### "),
            ("</h3>", "\n\n"),
            ("</H3>", "\n\n"),
            ("<h4>", "\n### "),
            ("<H4>", "\n### "),
            ("</h4>", "\n\n"),
            ("</H4>", "\n\n"),
            ("<li>", "\n- "),
            ("<LI>", "\n- "),
            ("</li>", "\n"),
            ("</LI>", "\n"),
            ("<ul>", "\n"),
            ("</ul>", "\n\n"),
            ("<ol>", "\n"),
            ("</ol>", "\n\n"),
            ("<hr>", "\n---\n"),
            ("<hr/>", "\n---\n"),
            ("<hr />", "\n---\n"),
        ];
        for (from, to) in replacements {
            if s.contains(from) {
                s = s.replace(from, to);
            }
        }
        s = strip_remaining_html_tags(&s);
    }

    decode_html_entities(&s)
}

fn strip_remaining_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            // Only treat as an HTML tag if the next char is `/` or an ASCII letter
            // (so `< 5` or `C++` comparisons are never stripped).
            let next_is_tag = chars
                .get(i + 1)
                .is_some_and(|c| *c == '/' || c.is_ascii_alphabetic());
            if next_is_tag
                && let Some(close_rel) = chars[i + 1..].iter().position(|c| *c == '>')
                && close_rel <= 120
            {
                let tag_inner: String = chars[i + 1..i + 1 + close_rel].iter().collect();
                let lower = tag_inner.trim().to_ascii_lowercase();
                if lower.starts_with("li ") {
                    out.push_str("\n- ");
                } else if lower.starts_with("h1 ")
                    || lower.starts_with("h2 ")
                    || lower.starts_with("h3 ")
                {
                    out.push_str("\n## ");
                } else if lower.starts_with("p ") || lower.starts_with("div ") {
                    out.push('\n');
                }
                i += close_rel + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    input
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&ndash;", "–")
        .replace("&#8211;", "–")
        .replace("&mdash;", "—")
        .replace("&#8212;", "—")
        .replace("&bull;", "•")
        .replace("&#8226;", "•")
        .replace("&hellip;", "…")
}

fn is_markdown_divider(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'))
}

fn parse_atx_heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = line[hashes..].trim();
    if rest.is_empty() {
        return None;
    }
    let rest = rest.trim_end_matches('#').trim();
    Some((hashes as u8, rest))
}

fn strip_unordered_bullet(line: &str) -> Option<&str> {
    for prefix in [
        "- ", "* ", "+ ", "• ", "◦ ", "▪ ", "● ", "– ", "— ", "\\- ", "\\* ", "\\+ ",
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some(rest.trim());
        }
    }
    if let Some(rest) = line.strip_prefix('•')
        && !rest.trim().is_empty()
    {
        return Some(rest.trim());
    }
    None
}

fn strip_ordered_bullet(line: &str) -> Option<(String, &str)> {
    let digits_len = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 || digits_len > 2 {
        return None;
    }
    let after_digits = &line[digits_len..];
    let rest = after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))
        .or_else(|| after_digits.strip_prefix("\\. "))
        .or_else(|| after_digits.strip_prefix("\\) "))?;
    let body = rest.trim();
    if body.is_empty() {
        return None;
    }
    Some((format!("{}.", &line[..digits_len]), body))
}

fn extract_standalone_bold_heading(line: &str) -> Option<String> {
    let inner = line
        .strip_prefix("**")
        .and_then(|s| s.strip_suffix("**"))
        .or_else(|| line.strip_prefix("__").and_then(|s| s.strip_suffix("__")))?;
    let trimmed = inner.trim().trim_end_matches(':').trim();
    if trimmed.is_empty()
        || trimmed.contains("**")
        || trimmed.chars().count() > 75
        || trimmed.ends_with('.')
    {
        return None;
    }
    Some(clean_inline_markdown(trimmed))
}

fn is_plain_section_label(line: &str) -> bool {
    if !line.ends_with(':') {
        return false;
    }
    let without_colon = line.trim_end_matches(':').trim();
    let char_len = without_colon.chars().count();
    let word_count = without_colon.split_whitespace().count();
    (3..=56).contains(&char_len)
        && word_count <= 7
        && !without_colon.contains("http://")
        && !without_colon.contains("https://")
        && !without_colon.contains('.')
}

/// Detects a concise colon-terminated lead-in phrase at the start of a bullet
/// or paragraph (e.g. `"Full-stack fundamentals: comfortable with..."`) so the
/// UI can emphasize the label cleanly without raw Markdown markers.
fn detect_colon_lead_in(text: &str) -> Option<std::ops::Range<usize>> {
    let colon_idx = text.find(':')?;
    let prefix = &text[..colon_idx];
    let after = &text[colon_idx + 1..];
    // Require whitespace after `:` followed by meaningful body text (excludes URLs like `https://`).
    let rest = after.strip_prefix(' ')?;
    if rest.trim().chars().count() < 10 {
        return None;
    }
    let prefix_trimmed = prefix.trim();
    let char_len = prefix_trimmed.chars().count();
    let word_count = prefix_trimmed.split_whitespace().count();
    let starts_alpha = prefix_trimmed
        .chars()
        .next()
        .is_some_and(char::is_alphabetic);
    if !starts_alpha
        || !(3..=50).contains(&char_len)
        || word_count > 7
        || prefix_trimmed.contains('.')
        || prefix_trimmed.contains('?')
        || prefix_trimmed.contains('!')
        || prefix_trimmed.contains(';')
        || prefix_trimmed.contains("http")
    {
        return None;
    }
    Some(0..(colon_idx + 1))
}

fn clean_inline_markdown(raw: &str) -> String {
    clean_inline_markdown_with_bold(raw).0
}

/// Cleans inline Markdown links, emphasis, code ticks, and backslash escapes
/// while returning valid UTF-8 byte ranges for `**bold**` / `__bold__` spans.
fn clean_inline_markdown_with_bold(raw: &str) -> (String, Vec<std::ops::Range<usize>>) {
    // 1. Convert `[Label](https://...)` links to `Label` and collapse stray whitespace first.
    let unlinked = strip_markdown_links(raw).replace('`', "");
    // 2. Strip matched single-asterisk emphasis (`*word*`) while leaving `**bold**` untouched.
    let no_single_italic = strip_single_asterisk_emphasis(&unlinked);
    // 3. Extract `**...**` and `__...__` spans into clean output + byte ranges,
    //    simultaneously collapsing consecutive whitespace and unescaping Markdown punctuation.
    let mut out = String::with_capacity(no_single_italic.len());
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let chars: Vec<char> = no_single_italic.chars().collect();
    let mut i = 0usize;
    let mut in_bold = false;
    let mut bold_delim = '*';
    let mut bold_start = 0usize;
    let mut last_was_space = true;

    let push_clean_char = |buf: &mut String, last_sp: &mut bool, ch: char| {
        if ch.is_whitespace() {
            if !*last_sp {
                buf.push(' ');
                *last_sp = true;
            }
        } else {
            buf.push(ch);
            *last_sp = false;
        }
    };

    while i < chars.len() {
        // Backslash-escaped Markdown punctuation (`\-`, `\*`, `\.`, `\+`, ...)
        if chars[i] == '\\'
            && let Some(&next) = chars.get(i + 1)
            && matches!(
                next,
                '-' | '*'
                    | '_'
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '#'
                    | '+'
                    | '.'
                    | '!'
                    | '&'
                    | '>'
                    | '<'
                    | '|'
                    | '~'
                    | '`'
                    | '\\'
            )
        {
            push_clean_char(&mut out, &mut last_was_space, next);
            i += 2;
            continue;
        }

        // Bold delimiter `**` or `__`
        if (chars[i] == '*' || chars[i] == '_') && chars.get(i + 1) == Some(&chars[i]) {
            let delim = chars[i];
            if !in_bold {
                // Only open bold if a matching closing pair exists later on the line.
                let has_closing = (i + 2..chars.len().saturating_sub(1))
                    .any(|j| chars[j] == delim && chars[j + 1] == delim);
                if has_closing {
                    in_bold = true;
                    bold_delim = delim;
                    bold_start = out.len();
                    i += 2;
                    continue;
                }
            } else if delim == bold_delim {
                let bold_end = out.trim_end().len();
                let mut start = bold_start;
                while start < bold_end && out.as_bytes()[start] == b' ' {
                    start += 1;
                }
                if start < bold_end
                    && out.is_char_boundary(start)
                    && out.is_char_boundary(bold_end)
                {
                    ranges.push(start..bold_end);
                }
                in_bold = false;
                i += 2;
                continue;
            }
            // Stray unpaired `**` / `__`: drop silently.
            i += 2;
            continue;
        }

        push_clean_char(&mut out, &mut last_was_space, chars[i]);
        i += 1;
    }

    let trimmed_len = out.trim_end().len();
    out.truncate(trimmed_len);
    ranges.retain(|r| r.start < r.end && r.end <= out.len());
    (out, ranges)
}

fn strip_single_asterisk_emphasis(input: &str) -> String {
    if !input.contains('*') {
        return input.to_string();
    }
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        // Leave `**` intact for the bold extractor.
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            out.push('*');
            out.push('*');
            i += 2;
            continue;
        }
        // Leave escaped `\*` intact for the unescaper.
        if chars[i] == '\\' && chars.get(i + 1) == Some(&'*') {
            out.push('\\');
            out.push('*');
            i += 2;
            continue;
        }
        if chars[i] == '*'
            && chars.get(i + 1).is_some_and(|c| !c.is_whitespace() && *c != '*')
            && let Some(end_rel) = (1..chars.len() - i).find(|&off| {
                chars[i + off] == '*'
                    && chars.get(i + off + 1) != Some(&'*')
                    && chars[i + off - 1] != '\\'
                    && !chars[i + off - 1].is_whitespace()
            })
        {
            for &ch in &chars[i + 1..i + end_rel] {
                out.push(ch);
            }
            i += end_rel + 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_markdown_links(input: &str) -> String {
    if !input.contains('[') || !input.contains("](") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(mid) = after_open.find("](") {
            let label = &after_open[..mid];
            let after_mid = &after_open[mid + 2..];
            if let Some(close) = after_mid.find(')') {
                let target = after_mid[..close].trim();
                if label.trim().is_empty() {
                    out.push_str(target);
                } else {
                    out.push_str(label.trim());
                }
                rest = &after_mid[close + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after_open;
    }
    out.push_str(rest);
    out
}

/// Outcome of a paginated live job search.
#[derive(Debug, Clone, Default)]
pub struct JobSearchResult {
    pub jobs: Vec<JobListing>,
    pub total_estimated: u64,
    pub page: usize,
    pub page_size: usize,
    pub has_next_page: bool,
    pub from_cache: bool,
    pub warnings: Vec<String>,
}

/// Optional deep link to search an external job board with an optimized query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSearchLink {
    pub platform: &'static str,
    pub url: String,
}

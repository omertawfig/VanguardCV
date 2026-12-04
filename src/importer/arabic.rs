//! Arabic text normalization, PDF visual-to-logical recovery, and language detection
//! for VanguardCV's Master CV importer.
//!
//! PDF text extractors (including `pdf-extract`) frequently emit Arabic text in two
//! problematic forms:
//! 1. **Arabic Presentation Forms** (`U+FB50..=U+FDFF`, `U+FE70..=U+FEFF`, including
//!    Lam-Alef ligatures `ﻻ`..`ﻶ`) instead of standard Unicode Arabic (`U+0600..=U+06FF`).
//! 2. **Visual Left-to-Right order** (characters and words reversed on each line)
//!    because PDF content streams place glyphs visually left-to-right.
//!
//! This module detects visual reversal at the document level using both contextual
//! glyph-form evidence (e.g. final forms appearing at word start) and Arabic
//! orthographic invariants (e.g. `ة` never starts a word; `ال` starts words; common
//! Arabic CV vocabulary), reverses RTL runs while preserving embedded LTR runs
//! (emails, URLs, years, Latin tech terms), and normalizes presentation forms to
//! clean standard Unicode Arabic.

use crate::contracts::CvLanguage;

/// Strips invisible Unicode bidi/formatting marks that commonly appear in PDFs/DOCX.
pub(crate) fn strip_bidi_controls(input: &str) -> String {
    input
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{061C}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
            )
        })
        .collect()
}

/// Converts Eastern Arabic-Indic (`٠-٩`) and Persian/Urdu (`۰-۹`) digits to ASCII `0-9`.
/// Used for regex/date/phone/page-number detection without altering user text.
pub(crate) fn digits_to_ascii(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            other => other,
        })
        .collect()
}

/// Normalizes Arabic Presentation Forms A & B (`U+FB50..=U+FDFF`, `U+FE70..=U+FEFC`)
/// into standard Unicode Arabic (`U+0600..=U+06FF`), expanding ligatures like `ﻻ` → `لا`.
pub(crate) fn normalize_presentation_forms(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(mapped) = map_presentation_form(ch) {
            out.push_str(mapped);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Produces a normalized Arabic matching key: strips diacritics (tashkeel) and
/// tatweel, normalizes presentation forms, unifies Alef forms (`أإآ` → `ا`),
/// Teh Marbuta (`ة` → `ه`), and Alef Maksura (`ى` → `ي`).
pub(crate) fn normalize_arabic_match_key(input: &str) -> String {
    let base = normalize_presentation_forms(&strip_bidi_controls(input));
    let mut out = String::with_capacity(base.len());
    for ch in base.chars() {
        match ch {
            // Arabic diacritics (harakat/tashkeel) & tatweel
            '\u{0640}' | '\u{064B}'..='\u{065F}' | '\u{0670}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ة' => out.push('ه'),
            'ى' => out.push('ي'),
            'ؤ' => out.push('و'),
            'ئ' => out.push('ي'),
            other => out.push(other),
        }
    }
    out
}

/// Normalizes an entire raw PDF text extraction for Arabic readability:
/// - Detects whether Arabic lines in the PDF were emitted in visual LTR order.
/// - Reorders visually reversed lines back to logical Unicode order while keeping
///   embedded LTR segments (years, emails, URLs, English words) intact.
/// - Converts Arabic Presentation Forms to standard Unicode Arabic.
/// - Strips stray bidi control characters.
pub(crate) fn normalize_pdf_arabic_document(raw_text: &str) -> String {
    if !CvLanguage::contains_arabic(raw_text) {
        return raw_text.to_string();
    }

    let reversed = detect_visually_reversed_arabic_document(raw_text);
    let normalized_nl = raw_text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out_lines = Vec::new();

    for line in normalized_nl.split('\n') {
        let stripped = strip_bidi_controls(line);
        let fixed = if reversed && CvLanguage::contains_arabic(&stripped) {
            let logical = reorder_visual_rtl_line(&stripped);
            normalize_presentation_forms(&logical)
        } else {
            normalize_presentation_forms(&stripped)
        };
        out_lines.push(fixed);
    }

    out_lines.join("\n")
}

/// Detects whether a PDF's Arabic text is in visual left-to-right (reversed) order.
pub(crate) fn detect_visually_reversed_arabic_document(raw_text: &str) -> bool {
    let mut reversed_score: i32 = 0;
    let mut logical_score: i32 = 0;

    // 1. Strongest signal: Arabic Presentation Forms contextual positions within words.
    //    In logical order: initial forms appear at word start, final forms at word end.
    //    In visual LTR order: final forms appear at word start, initial forms at word end!
    for token in raw_text.split_whitespace() {
        let arabic_chars: Vec<char> = token
            .chars()
            .filter(|c| is_arabic_letter_or_form(*c))
            .collect();
        if arabic_chars.len() < 2 {
            continue;
        }
        let first = arabic_chars[0];
        let last = arabic_chars[arabic_chars.len() - 1];

        if is_final_presentation_form(first) {
            reversed_score += 4;
        }
        if is_initial_presentation_form(last) {
            reversed_score += 4;
        }
        if is_initial_presentation_form(first) {
            logical_score += 4;
        }
        if is_final_presentation_form(last) {
            logical_score += 4;
        }
    }

    if reversed_score != logical_score && (reversed_score - logical_score).abs() >= 4 {
        return reversed_score > logical_score;
    }

    // 2. Orthographic & vocabulary cues on normalized Arabic words (handles PDFs that
    //    already map glyphs to standard U+0600..U+06FF but emit them visually L-to-R).
    let norm = normalize_presentation_forms(&strip_bidi_controls(raw_text));
    const LOGICAL_WORDS: &[&str] = &[
        "الخبرات",
        "الخبرة",
        "التعليم",
        "المهارات",
        "الملخص",
        "المهنية",
        "المهني",
        "الشهادات",
        "الدورات",
        "المشاريع",
        "اللغات",
        "الجوائز",
        "حاليا",
        "حالياً",
        "شركة",
        "جامعة",
        "بكالوريوس",
        "ماجستير",
        "مهندس",
        "مطور",
        "مدير",
        "تطوير",
        "تصميم",
        "إدارة",
        "العمل",
        "السيرة",
        "الذاتية",
        "الرياض",
        "جدة",
        "القاهرة",
        "دبي",
        "العربية",
        "التقنية",
        "البيانات",
        "الأنظمة",
        "الأمن",
        "البرمجيات",
    ];

    for token in norm.split_whitespace() {
        let clean: String = token
            .chars()
            .filter(|c| is_standard_arabic_letter(*c))
            .collect();
        let chars: Vec<char> = clean.chars().collect();
        if chars.len() < 2 {
            continue;
        }

        // Teh marbuta `ة` ONLY occurs at the end of an Arabic word, never at the start!
        if chars[0] == 'ة' {
            reversed_score += 5;
        }
        if *chars.last().unwrap() == 'ة' {
            logical_score += 3;
        }

        // Definite article `ال` at word start vs reversed `لا` at word end (for words len >= 4).
        if chars.len() >= 4 {
            if chars[0] == 'ا' && chars[1] == 'ل' {
                logical_score += 2;
            }
            if chars[chars.len() - 2] == 'ل' && chars[chars.len() - 1] == 'ا' {
                reversed_score += 2;
            }
        }

        // Known CV vocabulary in logical vs exact reversed spelling.
        if LOGICAL_WORDS.contains(&clean.as_str()) {
            logical_score += 6;
        } else {
            let rev: String = chars.iter().rev().collect();
            if LOGICAL_WORDS.contains(&rev.as_str()) {
                reversed_score += 6;
            }
        }
    }

    reversed_score > logical_score + 2
}

/// Reorders a single visually-LTR Arabic line back into logical Unicode reading order
/// while preserving internal character order of embedded LTR runs (Latin words, URLs,
/// emails, numbers/years, phone numbers).
pub(crate) fn reorder_visual_rtl_line(line: &str) -> String {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum RunKind {
        Rtl,
        Ltr,
        Neutral,
    }

    let mut runs: Vec<(RunKind, String)> = Vec::new();
    for ch in line.chars() {
        let kind = if is_arabic_letter_or_form(ch)
            || matches!(
                ch,
                '،' | '؛' | '؟' | '\u{0640}' | '\u{064B}'..='\u{065F}' | '\u{0670}'
            ) {
            RunKind::Rtl
        } else if ch.is_ascii_alphanumeric()
            || matches!(ch, '@' | '+' | '_' | '\\' | '~')
            || (ch.is_alphabetic() && !CvLanguage::is_arabic_char(ch))
        {
            RunKind::Ltr
        } else {
            RunKind::Neutral
        };

        if let Some((last_kind, last_text)) = runs.last_mut()
            && *last_kind == kind
        {
            last_text.push(ch);
            continue;
        }
        runs.push((kind, ch.to_string()));
    }

    // Coalesce neutral connectors (`.`, `/`, `:`, `-`, spaces) situated directly between
    // two LTR runs so URLs (`github.com/user`), emails (`a@b.sa`), dates (`2020 - 2024`),
    // and multi-word English phrases (`Rust and Python`, `+966 55 123 4567`) stay intact!
    let mut merged: Vec<(RunKind, String)> = Vec::with_capacity(runs.len());
    let mut i = 0;
    while i < runs.len() {
        if runs[i].0 == RunKind::Ltr {
            let mut combined = runs[i].1.clone();
            let mut j = i + 1;
            while j + 1 < runs.len()
                && runs[j].0 == RunKind::Neutral
                && runs[j + 1].0 == RunKind::Ltr
                && !runs[j].1.contains('|')
                && !runs[j].1.contains('•')
                && !runs[j].1.contains("   ")
            {
                combined.push_str(&runs[j].1);
                combined.push_str(&runs[j + 1].1);
                j += 2;
            }
            merged.push((RunKind::Ltr, combined));
            i = j;
        } else {
            merged.push(runs[i].clone());
            i += 1;
        }
    }

    // Reverse run order (visual left-to-right -> logical RTL reading order).
    merged.reverse();

    let mut out = String::with_capacity(line.len());
    for (kind, text) in merged {
        match kind {
            RunKind::Ltr => out.push_str(&text),
            RunKind::Rtl | RunKind::Neutral => {
                // Reverse characters (ToUnicode brackets in RTL PDFs are already
                // logically paired: '(' sits visually on the right, ')' on the left,
                // so reversing restores "(...)").
                for ch in text.chars().rev() {
                    out.push(ch);
                }
            }
        }
    }

    // Clean up HarfBuzz/Amiri PDF ToUnicode duplicate-alef tanween artifact
    // (e.g. "حالياً" extracted as "حاليا\u{064B}ا" or "حالي\u{064B}اا").
    let out = out
        .replace("ا\u{064B}ا", "اً")
        .replace("\u{064B}اا", "اً")
        .replace("\u{064B}ا", "اً");
    fix_inverted_arabic_parens(&out)
}

/// If a PDF emitted visually-unmirrored brackets (`(` on left, `)` on right),
/// reversing yields `")word("`. Detect and restore balanced `"(word)"`.
fn fix_inverted_arabic_parens(s: &str) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ')'
            && let Some(rel) = chars[i + 1..].iter().position(|&c| c == '(' || c == ')')
        {
            let close_idx = i + 1 + rel;
            if chars[close_idx] == '(' {
                chars[i] = '(';
                chars[close_idx] = ')';
                i = close_idx + 1;
                continue;
            }
        }
        i += 1;
    }
    chars.into_iter().collect()
}

/// Detects the predominant language (`CvLanguage::Arabic` vs `CvLanguage::English`)
/// of an imported document from its extracted lines.
pub(crate) fn detect_language_from_texts<'a>(texts: impl Iterator<Item = &'a str>) -> CvLanguage {
    let mut arabic_letters = 0usize;
    let mut latin_letters = 0usize;

    for text in texts {
        for ch in text.chars() {
            if is_arabic_letter_or_form(ch) {
                arabic_letters += 1;
            } else if ch.is_ascii_alphabetic() {
                latin_letters += 1;
            }
        }
    }

    let total = arabic_letters + latin_letters;
    if total == 0 {
        return CvLanguage::English;
    }
    if (arabic_letters >= 12 && (arabic_letters * 100 / total) >= 35)
        || (arabic_letters >= 6 && arabic_letters > latin_letters)
    {
        CvLanguage::Arabic
    } else {
        CvLanguage::English
    }
}

fn is_standard_arabic_letter(ch: char) -> bool {
    matches!(ch as u32, 0x0621..=0x063A | 0x0641..=0x064A | 0x0671..=0x06D3)
}

fn is_arabic_letter_or_form(ch: char) -> bool {
    let c = ch as u32;
    is_standard_arabic_letter(ch) || matches!(c, 0xFB50..=0xFDFF | 0xFE70..=0xFEFC)
}

/// Returns `true` for Arabic Presentation Forms-B initial glyphs.
fn is_initial_presentation_form(ch: char) -> bool {
    matches!(
        ch as u32,
        0xFE8B // ئ initial
            | 0xFE91 // ب initial
            | 0xFE97 // ت initial
            | 0xFE9B // ث initial
            | 0xFE9F // ج initial
            | 0xFEA3 // ح initial
            | 0xFEA7 // خ initial
            | 0xFEB3 // س initial
            | 0xFEB7 // ش initial
            | 0xFEBB // ص initial
            | 0xFEBF // ض initial
            | 0xFEC3 // ط initial
            | 0xFEC7 // ظ initial
            | 0xFECB // ع initial
            | 0xFECF // غ initial
            | 0xFED3 // ف initial
            | 0xFED7 // ق initial
            | 0xFEDB // ك initial
            | 0xFEDF // ل initial
            | 0xFEE3 // م initial
            | 0xFEE7 // ن initial
            | 0xFEEB // ه initial
            | 0xFEF3 // ي initial
    )
}

/// Returns `true` for Arabic Presentation Forms-B final glyphs.
fn is_final_presentation_form(ch: char) -> bool {
    matches!(
        ch as u32,
        0xFE82 // آ final
            | 0xFE84 // أ final
            | 0xFE86 // ؤ final
            | 0xFE88 // إ final
            | 0xFE8A // ئ final
            | 0xFE8E // ا final
            | 0xFE90 // ب final
            | 0xFE94 // ة final
            | 0xFE96 // ت final
            | 0xFE9A // ث final
            | 0xFE9E // ج final
            | 0xFEA2 // ح final
            | 0xFEA6 // خ final
            | 0xFEAA // د final
            | 0xFEAC // ذ final
            | 0xFEAE // ر final
            | 0xFEB0 // ز final
            | 0xFEB2 // س final
            | 0xFEB6 // ش final
            | 0xFEBA // ص final
            | 0xFEBE // ض final
            | 0xFEC2 // ط final
            | 0xFEC6 // ظ final
            | 0xFECA // ع final
            | 0xFECE // غ final
            | 0xFED2 // ف final
            | 0xFED6 // ق final
            | 0xFEDA // ك final
            | 0xFEDE // ل final
            | 0xFEE2 // م final
            | 0xFEE6 // ن final
            | 0xFEEA // ه final
            | 0xFEEE // و final
            | 0xFEF0 // ى final
            | 0xFEF2 // ي final
            | 0xFEF6 // لآ final
            | 0xFEF8 // لأ final
            | 0xFEFA // لإ final
            | 0xFEFC // لا final
    )
}

/// Maps Arabic Presentation Forms-A/B glyphs back to standard Unicode Arabic.
fn map_presentation_form(ch: char) -> Option<&'static str> {
    let s = match ch as u32 {
        // Common Presentation Forms-A (Persian/Urdu letters & ligatures)
        0xFB56..=0xFB59 => "پ",
        0xFB7A..=0xFB7D => "چ",
        0xFB8A..=0xFB8B => "ژ",
        0xFB8E..=0xFB91 => "ک",
        0xFB92..=0xFB95 => "گ",
        0xFBFC..=0xFBFF => "ی",
        0xFDF2 => "الله",
        0xFDF3 => "أكبر",
        0xFDF4 => "محمد",
        0xFDFA => "صلى الله عليه وسلم",
        0xFDFB => "جل جلاله",

        // Arabic Presentation Forms-B: Harakat
        0xFE70..=0xFE71 => "\u{064B}",
        0xFE72 => "\u{064C}",
        0xFE74 => "\u{064D}",
        0xFE76..=0xFE77 => "\u{064E}",
        0xFE78..=0xFE79 => "\u{064F}",
        0xFE7A..=0xFE7B => "\u{0650}",
        0xFE7C..=0xFE7D => "\u{0651}",
        0xFE7E..=0xFE7F => "\u{0652}",

        // Arabic Presentation Forms-B: Letters
        0xFE80 => "ء",
        0xFE81..=0xFE82 => "آ",
        0xFE83..=0xFE84 => "أ",
        0xFE85..=0xFE86 => "ؤ",
        0xFE87..=0xFE88 => "إ",
        0xFE89..=0xFE8C => "ئ",
        0xFE8D..=0xFE8E => "ا",
        0xFE8F..=0xFE92 => "ب",
        0xFE93..=0xFE94 => "ة",
        0xFE95..=0xFE98 => "ت",
        0xFE99..=0xFE9C => "ث",
        0xFE9D..=0xFEA0 => "ج",
        0xFEA1..=0xFEA4 => "ح",
        0xFEA5..=0xFEA8 => "خ",
        0xFEA9..=0xFEAA => "د",
        0xFEAB..=0xFEAC => "ذ",
        0xFEAD..=0xFEAE => "ر",
        0xFEAF..=0xFEB0 => "ز",
        0xFEB1..=0xFEB4 => "س",
        0xFEB5..=0xFEB8 => "ش",
        0xFEB9..=0xFEBC => "ص",
        0xFEBD..=0xFEC0 => "ض",
        0xFEC1..=0xFEC4 => "ط",
        0xFEC5..=0xFEC8 => "ظ",
        0xFEC9..=0xFECC => "ع",
        0xFECD..=0xFED0 => "غ",
        0xFED1..=0xFED4 => "ف",
        0xFED5..=0xFED8 => "ق",
        0xFED9..=0xFEDC => "ك",
        0xFEDD..=0xFEE0 => "ل",
        0xFEE1..=0xFEE4 => "م",
        0xFEE5..=0xFEE8 => "ن",
        0xFEE9..=0xFEEC => "ه",
        0xFEED..=0xFEEE => "و",
        0xFEEF..=0xFEF0 => "ى",
        0xFEF1..=0xFEF4 => "ي",

        // Lam-Alef ligatures
        0xFEF5..=0xFEF6 => "لآ",
        0xFEF7..=0xFEF8 => "لأ",
        0xFEF9..=0xFEFA => "لإ",
        0xFEFB..=0xFEFC => "لا",

        _ => return None,
    };
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_presentation_forms_and_lam_alef_ligatures() {
        // "الإدارة" in presentation forms + Lam-Alef ligature
        let raw = "\u{FE8D}\u{FEF9}\u{FEA9}\u{FE8D}\u{FEAD}\u{FE93}";
        assert_eq!(normalize_presentation_forms(raw), "الإدارة");
    }

    #[test]
    fn detects_and_reorders_visually_reversed_arabic_pdf_text() {
        // Visually reversed Arabic lines with embedded LTR year range and English word
        let visual = "ةينهملا تاربخلا\n2020 - 2024 ةثيدحلا ةينقتلا ةكرش\nRust ةغلب ةمظنأ ريوطت";
        assert!(detect_visually_reversed_arabic_document(visual));

        let fixed = normalize_pdf_arabic_document(visual);
        let lines: Vec<&str> = fixed.lines().collect();
        assert_eq!(lines[0], "الخبرات المهنية");
        assert!(lines[1].contains("شركة التقنية الحديثة"));
        assert!(lines[1].contains("2020 - 2024"));
        assert!(lines[2].contains("تطوير أنظمة بلغة"));
        assert!(lines[2].contains("Rust"));
    }

    #[test]
    fn preserves_already_logical_arabic_text_without_reversing() {
        let logical = "الخبرات المهنية\nشركة السحابة الآمنة   أبريل 2022 - (حالياً)\nتطوير أنظمة أمنية بلغة Rust";
        assert!(!detect_visually_reversed_arabic_document(logical));
        assert_eq!(normalize_pdf_arabic_document(logical), logical);
    }

    #[test]
    fn detects_arabic_vs_english_language() {
        let ar = [
            "الملخص المهني",
            "مهندس برمجيات بخبرة في Rust وAWS",
            "الخبرات المهنية",
        ];
        assert_eq!(
            detect_language_from_texts(ar.into_iter()),
            CvLanguage::Arabic
        );

        let en = [
            "PROFESSIONAL EXPERIENCE",
            "Senior Rust Engineer at Acme",
            "Education",
        ];
        assert_eq!(
            detect_language_from_texts(en.into_iter()),
            CvLanguage::English
        );
    }

    #[test]
    fn converts_arabic_indic_digits_to_ascii() {
        assert_eq!(digits_to_ascii("٢٠٢٠ - ٢٠٢٤"), "2020 - 2024");
        assert_eq!(digits_to_ascii("صفحة ١ من ٢"), "صفحة 1 من 2");
    }
}

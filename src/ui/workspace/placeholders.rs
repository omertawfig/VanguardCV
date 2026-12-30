pub fn master_title(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: مهندس أمن سيبراني أول"
    } else {
        "e.g., Principal Security Engineer"
    }
}

pub fn master_title_optional(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اختياري — اتركه فارغاً للتسمية التلقائية"
    } else {
        "Optional — leave blank to auto-name from your prompt"
    }
}

pub fn master_craft_prompt(is_rtl: bool) -> &'static str {
    if is_rtl {
        "الصق رسائل واتساب أو ملاحظاتك أو خبراتك ودوراتك أو أي تفاصيل تريد إضافتها للسيرة الذاتية…"
    } else {
        "Paste WhatsApp messages, rough career notes, roles, projects, or courses you want in your CV…"
    }
}

pub fn rename_cv(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اسم السيرة الذاتية"
    } else {
        "CV name"
    }
}

pub fn section_title(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: أبرز المشاريع"
    } else {
        "e.g., Selected Projects"
    }
}

pub fn rename_section(is_rtl: bool) -> &'static str {
    if is_rtl {
        "عنوان القسم"
    } else {
        "Section title"
    }
}

pub fn summary_text(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اكتب نبذة مهنية موجزة ومباشرة عن خبرتك…"
    } else {
        "Write a concise, factual introduction to your experience…"
    }
}

pub fn entry_org(is_rtl: bool) -> &'static str {
    if is_rtl {
        "الشركة أو الجامعة"
    } else {
        "Organization or university"
    }
}

pub fn entry_role(is_rtl: bool) -> &'static str {
    if is_rtl {
        "المسمى الوظيفي أو المؤهل"
    } else {
        "Role or qualification"
    }
}

pub fn entry_start(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: أبريل 2022"
    } else {
        "e.g., Apr 2022"
    }
}

pub fn entry_end(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: حتى الآن أو ديسمبر 2024"
    } else {
        "e.g., Present or Dec 2024"
    }
}

pub fn bullet_text(is_rtl: bool) -> &'static str {
    if is_rtl {
        "صف ما أنجزته والأثر القابل للقياس…"
    } else {
        "Describe what you accomplished and the measurable impact…"
    }
}

pub fn cat_label(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: لغات البرمجة"
    } else {
        "e.g., Programming Languages"
    }
}

pub fn cat_items(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مهارات مفصولة بفواصل، مثال: Rust، Python، Kubernetes"
    } else {
        "Comma-separated skills, e.g., Rust, Python, Go, Kubernetes"
    }
}

pub fn pii_name(is_rtl: bool) -> &'static str {
    if is_rtl {
        "الاسم الكامل"
    } else {
        "Full name"
    }
}

pub fn pii_headline(is_rtl: bool) -> &'static str {
    if is_rtl {
        "المسمى المهني"
    } else {
        "Professional headline"
    }
}

pub fn pii_location(is_rtl: bool) -> &'static str {
    if is_rtl {
        "المدينة، الدولة أو عن بُعد"
    } else {
        "City, Country or Remote"
    }
}

pub fn social_platform(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: GitHub أو LinkedIn أو معرض الأعمال"
    } else {
        "e.g., GitHub, LinkedIn, Portfolio"
    }
}

pub fn custom_field_label(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: تصريح العمل أو الرخصة المهنية"
    } else {
        "e.g., Security Clearance, Work Authorization"
    }
}

pub fn custom_field_value(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: متاح فوراً / رخصة سارية"
    } else {
        "e.g., UK SC Cleared / EU Citizen"
    }
}

pub fn proposal_edit(is_rtl: bool) -> &'static str {
    if is_rtl {
        "عدّل النص المقترح قبل اعتماده…"
    } else {
        "Edit the proposed text before keeping it…"
    }
}

pub fn ai_whole_cv_prompt(is_rtl: bool) -> &'static str {
    if is_rtl {
        "مثال: اختصر السيرة الذاتية لتناسب صفحة واحدة، أو حسّن الأسلوب المهني…"
    } else {
        "e.g., Compress to fit 1 page, tighten bullets, or shift to an executive tone…"
    }
}

pub fn ai_section_prompt(is_rtl: bool) -> &'static str {
    if is_rtl {
        "تعليمات اختيارية، مثال: اختصر الصياغة وأبرز الإنجازات بالأرقام…"
    } else {
        "Optional instruction, e.g., Tighten phrasing, quantify impact, or reorder for relevance…"
    }
}

pub fn ai_entry_prompt(is_rtl: bool) -> &'static str {
    if is_rtl {
        "تعليمات اختيارية، مثال: أبرز أثر القيادة واختصر النقاط إلى 3 نقاط قوية…"
    } else {
        "Optional instruction, e.g., Highlight leadership impact and condense to 3 strong bullets…"
    }
}

pub fn ai_bullet_prompt(is_rtl: bool) -> &'static str {
    if is_rtl {
        "تعليمات اختيارية، مثال: أبرز الأثر بالأرقام واختصر النقطة في سطر واحد…"
    } else {
        "Optional instruction, e.g., Quantify impact and tighten to one line…"
    }
}

pub fn ai_variation_title(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اسم اختياري للنسخة الجديدة (اتركه فارغاً للتسمية التلقائية)"
    } else {
        "Optional variation name (leave blank to auto-name)"
    }
}

pub fn translate_title(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اتركه فارغاً لترجمة اسم السيرة الذاتية تلقائياً"
    } else {
        "Leave blank to auto-translate the CV title"
    }
}

pub fn translate_notes(is_rtl: bool) -> &'static str {
    if is_rtl {
        "اختياري: مثال: أبقِ المصطلحات التقنية بالإنجليزية، أو استخدم أسلوباً رسمياً…"
    } else {
        "Optional: e.g., Keep technical acronyms in English, or use formal executive tone…"
    }
}

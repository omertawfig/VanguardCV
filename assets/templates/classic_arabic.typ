// VanguardCV — Classic Arabic Serif resume template (Arabic / RTL).
//
// Mirrors `classic_serif.typ` in exact A4 geometry, margins, visual hierarchy,
// section rules, and two-column timeline structure, adapted natively for
// right-to-left Arabic typography using bundled Amiri + Libertinus Serif.

#let cv(data) = {
  set page(
    paper: "a4",
    margin: (top: 0.6in, bottom: 0.6in, left: 0.65in, right: 0.65in),
  )
  set text(
    font: ("Amiri", "Libertinus Serif"),
    size: 10.5pt,
    lang: "ar",
    dir: rtl,
    fill: black,
  )
  set par(leading: 0.65em, spacing: 0.65em, justify: false)

  // -------------------------------------------------------------------------
  // Centered contact header (RTL with LTR isolation for emails, phones, URLs)
  // -------------------------------------------------------------------------
  align(center, block(width: 100%)[
    #text(size: 18pt, weight: "bold")[#data.name]
    #linebreak()
    #if data.headline != none [
      #text(size: 11.5pt, weight: "bold")[#data.headline]
      #linebreak()
    ]
    #if data.contacts.len() > 0 [
      #text(size: 9.5pt)[
        #for (i, item) in data.contacts.enumerate() {
          if i > 0 [ | ]
          if item.ltr {
            text(dir: ltr)[#item.text]
          } else [
            #item.text
          ]
        }
      ]
    ]
    #if data.links.len() > 0 [
      #if data.contacts.len() > 0 [ #linebreak() ]
      #text(size: 9.5pt)[
        #for (i, item) in data.links.enumerate() {
          if i > 0 [ | ]
          if item.url != none {
            if item.ltr {
              link(item.url)[#text(dir: ltr)[#item.text]]
            } else {
              link(item.url)[#item.text]
            }
          } else if item.ltr {
            text(dir: ltr)[#item.text]
          } else [
            #item.text
          ]
        }
      ]
    ]
  ])

  // -------------------------------------------------------------------------
  // Sections
  // -------------------------------------------------------------------------
  for section in data.sections {
    block(breakable: false, sticky: true, above: 9pt, below: 3pt)[
      #(metadata("sec:" + section.id) + text(size: 11.5pt, weight: "bold", section.title))
      #v(-3pt)
      #line(length: 100%, stroke: 0.6pt)
    ]

    if section.kind == "summary" {
      metadata("sum:" + section.id) + text(section.text)
    } else if section.kind == "timeline" {
      for entry in section.entries {
        block(breakable: false, sticky: true)[
          #grid(
            columns: (1fr, auto),
            column-gutter: 12pt,
            align: (right, left),
            metadata("ent:" + entry.id) + text(weight: "bold", entry.heading),
            text(weight: "bold", entry.dates),
          )
          #if entry.secondary != none [
            #text(weight: "bold", entry.secondary)
          ]
        ]
        for bullet in entry.bullets {
          grid(
            columns: (12pt, 1fr),
            align: (right, right),
            metadata("bul:" + bullet.id) + text("•"),
            text(bullet.text),
          )
        }
        v(4pt)
      }
    } else if section.kind == "inline" {
      for cat in section.categories {
        par[
          #metadata("cat:" + cat.id)• #text(weight: "bold")[#cat.label:]
          #if cat.items.len() > 0 [ #cat.items.join(cat.separator)]
        ]
      }
    } else if section.kind == "bullets" {
      for item in section.items {
        grid(
          columns: (12pt, 1fr),
          align: (right, right),
          metadata("bul:" + item.id) + text("•"),
          text(item.text),
        )
      }
    }
  }
}

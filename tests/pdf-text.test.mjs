import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  assembleChapters,
  chooseChapterStarts,
  cleanInline,
  detectFontHeadings,
  detectPatternHeadings,
  detectTitleVolume,
  joinChapterText,
  parseFilenameMeta,
  parsePrintedToc,
  stripRepeatedHeaderFooter,
  volumeLabelFromText,
} from '../src/lib/pdfText.ts'

const L = (text, fontSize = 12) => ({ text, fontSize })
const page = (...texts) => texts.flatMap((t) => (Array.isArray(t) ? t : [L(t)]))

describe('cleanInline', () => {
  it('removes zero-width chars and normalizes NBSP', () => {
    assert.equal(cleanInline('a​b c'), 'ab c')
  })
})

describe('stripRepeatedHeaderFooter', () => {
  const words = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot']

  it('removes a footer repeated on most pages', () => {
    const pages = words.map((word, i) =>
      page(`Body ${word} starts here with enough text`, `middle ${i}`, `Series Title | volume 1    ANTEIKU TL | ${i + 1}`),
    )
    const cleaned = stripRepeatedHeaderFooter(pages)
    for (const p of cleaned) {
      assert.ok(!p.some((l) => l.text.includes('ANTEIKU')))
      assert.ok(p.some((l) => l.text.startsWith('Body')))
    }
  })

  it('keeps unique lines', () => {
    const pages = words.map((word) => page(`Unique ${word} heading line`, 'body'))
    const cleaned = stripRepeatedHeaderFooter(pages)
    assert.ok(cleaned.every((p) => p.some((l) => l.text.startsWith('Unique'))))
  })
})

describe('joinChapterText', () => {
  it('joins wrapped lines and keeps paragraph breaks', () => {
    const text = joinChapterText([page('First line', 'second line.', '', 'New para.')])
    assert.equal(text, 'First line second line.\n\nNew para.')
  })

  it('continues a paragraph across pages without terminal punctuation', () => {
    const text = joinChapterText([page('He walked into the', 'room and sat'), page('down quietly.')])
    assert.equal(text, 'He walked into the room and sat down quietly.')
  })

  it('breaks paragraphs at page boundaries after a sentence end', () => {
    const text = joinChapterText([page('The end of a chapter note.'), page('Bab berikutnya dimulai.')])
    assert.equal(text, 'The end of a chapter note.\n\nBab berikutnya dimulai.')
  })

  it('glues hyphenated word breaks', () => {
    const text = joinChapterText([page('kata terbimu-', 'la dengan baik')])
    assert.equal(text, 'kata terbimula dengan baik')
  })
})

describe('detectFontHeadings', () => {
  it('finds 24pt headings and merges wrapped lines', () => {
    const pages = [
      page('Some body text here for the median size calculation of this page.'),
      [L('Bab Satu: Judul yang', 24), L('Sangat Panjang Sekali', 24), L('Isi bab dimulai di sini.', 12)],
      page('More body text that is long enough to matter for the median.'),
    ]
    const headings = detectFontHeadings(pages)
    assert.equal(headings.length, 1)
    assert.equal(headings[0].title, 'Bab Satu: Judul yang Sangat Panjang Sekali')
    assert.equal(headings[0].pageIndex, 1)
    assert.equal(headings[0].headingLineCount, 2)
  })

  it('ignores the printed TOC page', () => {
    const body = (n) =>
      Array.from({ length: n }, (_, i) => L(`Body paragraph number ${i} with plenty of text here.`))
    const pages = [
      [L('Table of Contents', 24), L('Bab 1 ______ 9', 12), ...body(6)],
      [L('Bab 1 – Awal', 24), L('Body.', 12), ...body(6)],
    ]
    const headings = detectFontHeadings(pages)
    assert.deepEqual(headings.map((h) => h.title), ['Bab 1 – Awal'])
  })
})

describe('detectPatternHeadings', () => {
  it('matches Indonesian spelled-out chapter numbers', () => {
    const pages = [
      page('Prolog: Awal'),
      page('Bab Satu: Gadis Penyihir'),
      page('Bab Sepuluh: Keluarga'),
      page('Isi bab yang panjang sekali dan berakhir dengan titik.'),
    ]
    const headings = detectPatternHeadings(pages)
    assert.deepEqual(
      headings.map((h) => h.title),
      ['Prolog: Awal', 'Bab Satu: Gadis Penyihir', 'Bab Sepuluh: Keluarga'],
    )
  })
})

describe('parsePrintedToc', () => {
  it('parses dot-leader lines', () => {
    const pages = [
      page(
        'Table of Contents',
        'Prolog :______________ 7',
        'Bab 1-Finea Sang Centaur :_____________9',
        'Catatan Penulis : ___________222',
      ),
    ]
    assert.deepEqual(parsePrintedToc(pages), [
      { title: 'Prolog', printedPage: 7 },
      { title: 'Bab 1-Finea Sang Centaur', printedPage: 9 },
      { title: 'Catatan Penulis', printedPage: 222 },
    ])
  })
})

describe('chooseChapterStarts', () => {
  const bookPages = () => [
    page('cover only footer'),
    [L('Prolog', 24), L('Isi prolog yang cukup panjang untuk dibaca.', 12)],
    [L('Bab 1 – Awal', 24), L('Isi bab satu yang cukup panjang untuk dibaca.', 12)],
    page('More body text without any heading at all here.'),
  ]

  it('prefers a validated outline and warns about font extras', () => {
    const pages = bookPages()
    // add an unstyled scene subtitle page (looks like a heading, is not)
    pages.push([L('Diskusi di Atas Kapal', 12), L('Dialog dimulai.', 12)])
    const result = chooseChapterStarts({
      outline: [
        { title: 'Prolog', pageIndex: 1 },
        { title: 'Bab 1 – Awal', pageIndex: 2 },
      ],
      pages,
    })
    assert.equal(result.strategy, 'outline')
    assert.equal(result.starts.length, 2)
  })

  it('falls back to font headings when the outline is empty', () => {
    const result = chooseChapterStarts({ outline: [], pages: bookPages() })
    assert.equal(result.strategy, 'font')
    assert.deepEqual(
      result.starts.map((s) => s.title),
      ['Prolog', 'Bab 1 – Awal'],
    )
  })

  it('rejects an outline that does not match page headings', () => {
    const result = chooseChapterStarts({
      outline: [{ title: 'Totally Different', pageIndex: 1 }],
      pages: bookPages(),
    })
    assert.equal(result.strategy, 'font')
  })
})

describe('assembleChapters', () => {
  it('drops heading lines and splits ranges by start pages', () => {
    const pages = [
      [L('Prolog', 24), L('Isi prolog.', 12)],
      [L('Bab 1 – Awal', 24), L('Isi bab satu', 12), L('', 12), L('Paragraf kedua.', 12)],
    ]
    const chapters = assembleChapters(pages, [
      { title: 'Prolog', pageIndex: 0, headingLineCount: 1 },
      { title: 'Bab 1 – Awal', pageIndex: 1, headingLineCount: 1 },
    ])
    assert.equal(chapters.length, 2)
    assert.equal(chapters[0].text, 'Isi prolog.')
    assert.equal(chapters[1].text, 'Isi bab satu\n\nParagraf kedua.')
    assert.equal(chapters[1].startPage, 1)
    assert.equal(chapters[1].endPage, 1)
  })
})

describe('title and volume detection', () => {
  it('prefers the footer over wrong PDF metadata (Water Magician case)', () => {
    const result = detectTitleVolume({
      footerLine: 'The Water Magician Arc 3 | volume  2    ANTEIKU TL | 1',
      fileName: 'tr_anteiku_tl_the_water_magician_volume_2_arc_3_part_1.pdf',
      metadataTitle: 'The Mugen Gacha LVL 9999 volume 12 [ANTEIKU TL]',
    })
    assert.equal(result.title, 'The Water Magician Arc 3')
    assert.equal(result.volumeLabel, 'Volume 2 Arc 3 Part 1')
  })

  it('parses the Mugen Gacha filename', () => {
    const meta = parseFilenameMeta('tr_anteiku_tl_the_mugen_gacha_lvl_9999_volume_12.pdf')
    assert.equal(meta.title, 'the mugen gacha lvl 9999')
    assert.equal(meta.volumeLabel, 'Volume 12')
  })

  it('extracts volume labels from metadata text', () => {
    assert.equal(volumeLabelFromText('The Mugen Gacha LVL 9999 volume 12 [ANTEIKU TL]'), 'Volume 12')
    assert.equal(volumeLabelFromText('plain title'), null)
  })

  it('falls back to filename then metadata', () => {
    const result = detectTitleVolume({
      fileName: 'tr_anteiku_tl_tensura_ex_part_1.pdf',
      metadataTitle: 'That Time I Got Reincarnated as a SLIME EX [ANTEIKU TL]',
    })
    assert.equal(result.title, 'tensura ex')
    assert.equal(result.volumeLabel, 'Part 1')
  })
})

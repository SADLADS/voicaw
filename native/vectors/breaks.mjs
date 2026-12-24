// Where Chrome may break lines, and where words are, for client/src/line_breaks.rs and
// client/src/editor/words.rs: node native/vectors/breaks.mjs
import { writeFileSync } from 'node:fs';
import { launchChrome } from '../../e2e/helpers.mjs';

const texts = [
  'The quick brown fox, jumping over 1,234.50 lazy dogs (all of them). Really?! Yes: "quoted" text…',
  'Well-known e-mail — a dash – and an en-dash; it’s 50% off/on, $5.00 or 5€, C++ & C#, a_b, #tag @name',
  'https://example.com/some/long-path/file_name.html?query=one&other=two%20three#part-2 and www.a.example/b',
  'One  two   three    ', 'a\u00a0b c\u200bd e\u00adf', 'x=1+2*3/4-5 -5 a-1 1-2 -a (-b) a/b 1/2 [x][y]{z} <tag> \\n ~/code ../up',
  'Привет! Как дела? Давно не виделись — кто-нибудь придёт в «Кафе» завтра?', 'Příliš žluťoučký kůň, Größe, İstanbul',
  '今日はとても寒いですね。明日は「雪」が降るかもしれません。ちょっとコーヒーを飲みましょうー!', 'カタカナとABCと漢字123、(括弧)・点。', '你好,世界!我们今天去吃饭吧。', '안녕하세요 오늘 날씨가 좋네요.',
  'สวัสดีครับ วันนี้อากาศดีมาก ไปกินข้าวกันไหม', 'ผมจะไปโรงเรียนพรุ่งนี้ตอนเช้า แล้วจะกลับบ้านเย็นๆ', 'ภาษาไทยไม่มีการเว้นวรรคระหว่างคำทำให้การตัดบรรทัดเป็นเรื่องยาก',
  'เจอกันที่ร้านกาแฟหน้ามหาวิทยาลัยตอนบ่ายสามโมงนะ (อย่าลืม) 555', 'ลองใช้ Voicaw สิ ดีมากๆเลย',
  '🎉🍕 ❤️😂 👋🏽👨‍👩‍👧‍👦 🏳️‍🌈🇯🇵🇬🇧 a🎉b 🎉! (🎉) ☕and', '\ufffc\ufffc, hi \ufffc! (\ufffc) a\ufffcb \ufffc.', 'word\u2014word word\u2026word ¿qué? ¡sí! «mot» ‘a’ “b”',
];

const browser = await launchChrome();
try {
  const page = await browser.newPage();
  await page.setContent('<!doctype html><html lang="en"><body><div style="width:0;white-space:pre-wrap;font:15px sans-serif"></div>');
  const lines = await page.evaluate((all) => all.map((text) => {
    const box = document.querySelector('div');
    // As the message box has them: objects are elements in the line, not characters.
    box.replaceChildren(...text.split(/(\ufffc)/).filter(Boolean).map((part) => {
      if (part !== '\ufffc') return document.createTextNode(part);
      const object = document.createElement('span');
      object.style.cssText = 'display:inline-block;width:20px;height:10px';
      return object;
    }));
    const breaks = [];
    let place = 0;
    let row = null;
    const see = (rect, length) => {
      if (rect && row !== null && rect.bottom > row + 8) breaks.push(place);
      if (rect) row = rect.bottom;
      place += length;
    };
    for (const node of box.childNodes) {
      if (node.nodeType === 1) { see(node.getBoundingClientRect(), 1); continue; }
      let at = 0;
      for (const { segment } of new Intl.Segmenter('en', { granularity: 'grapheme' }).segment(node.data)) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at += segment.length);
        const rects = range.getClientRects();
        see(segment === ' ' && !rects.length ? null : rects[rects.length - 1], segment.length);
      }
    }
    return breaks;
  }), texts);
  const words = await page.evaluate((all) => all.map((text) => [...new Intl.Segmenter('en', { granularity: 'word' }).segment(text)].map((s) => s.index).slice(1)), texts);
  writeFileSync(new URL('data/breaks.json', import.meta.url), `${JSON.stringify(texts.map((text, i) => ({ text, lines: lines[i], words: words[i] })))}\n`);
} finally {
  await browser.close();
}

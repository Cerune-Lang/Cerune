'use strict';

const fs = require('node:fs');
const path = require('node:path');

const SANS_JA = "'Inter', 'Hiragino Kaku Gothic ProN', 'Hiragino Sans', 'Yu Gothic', Meiryo, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif";
const SANS_EN = "'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif";
const MONO = "ui-monospace, 'SFMono-Regular', Consolas, 'Liberation Mono', Menlo, monospace";

const PALETTE = {
  light: {
    bg1: '#f7fbff',
    bg2: '#ffffff',
    surface: '#ffffff',
    surfaceSubtle: '#f2f8fd',
    surfaceTint: '#eaf4fd',
    codeBg: '#f5f9fd',
    border: '#cfe1ef',
    borderStrong: '#9ec6e6',
    accentBorder: '#5ba4f8',
    accent: '#126c96',
    accentLow: '#e2f2ff',
    accentHigh: '#084462',
    brand1: '#83bcff',
    ink: '#16283e',
    inkSub: '#35506b',
    inkMuted: '#5e7a94',
    star: '#7cb8ff',
    flow: '#3b8eea',
    kw: '#126c96',
    type: '#2563eb',
    val: '#0f766e',
    hlFill: '#dff0ff',
    hlStroke: '#5ba4f8',
    pillBg: '#edf6fe',
    pillBorder: '#c4def2',
    pillText: '#15577c',
  },
  dark: {
    bg1: '#0c1625',
    bg2: '#101e31',
    surface: '#122236',
    surfaceSubtle: '#0e1a2b',
    surfaceTint: '#162d46',
    codeBg: '#0b1422',
    border: '#263f5b',
    borderStrong: '#35577b',
    accentBorder: '#6cc5f0',
    accent: '#80e1ed',
    accentLow: '#16364d',
    accentHigh: '#d5faff',
    brand1: '#8ec6ff',
    ink: '#f1f8ff',
    inkSub: '#c5daea',
    inkMuted: '#86a2ba',
    star: '#80e1ed',
    flow: '#80e1ed',
    kw: '#80e1ed',
    type: '#8ec6ff',
    val: '#7ee8c7',
    hlFill: '#163852',
    hlStroke: '#6cc5f0',
    pillBg: '#152b42',
    pillBorder: '#2b4a69',
    pillText: '#a5e8f4',
  },
};

function fourStar(cx, cy, r, fill, cls = '', opacity = 1) {
  const i = r * 0.28;
  const d = `M ${cx} ${cy - r} Q ${cx + i * 0.35} ${cy - i * 0.35} ${cx + r} ${cy} Q ${cx + i * 0.35} ${cy + i * 0.35} ${cx} ${cy + r} Q ${cx - i * 0.35} ${cy + i * 0.35} ${cx - r} ${cy} Q ${cx - i * 0.35} ${cy - i * 0.35} ${cx} ${cy - r} Z`;
  return `<path d="${d}" fill="${fill}" opacity="${opacity}"${cls ? ` class="${cls}"` : ''}/>`;
}

function animCss(prefix) {
  return `
    @keyframes ${prefix}-flow { to { stroke-dashoffset: -28; } }
    @keyframes ${prefix}-twinkle { 0%, 100% { opacity: 0.45; transform: scale(0.92); } 50% { opacity: 1; transform: scale(1.08); } }
    .${prefix}-flow { stroke-dasharray: 6 8; animation: ${prefix}-flow 1.8s linear infinite; }
    .${prefix}-twinkle { transform-box: fill-box; transform-origin: center; animation: ${prefix}-twinkle 3.8s ease-in-out infinite; }
    @media (prefers-reduced-motion: reduce) {
      .${prefix}-flow, .${prefix}-twinkle { animation: none; }
    }`;
}

function renderPipeline(lang, theme) {
  const c = PALETTE[theme];
  const sans = lang === 'ja' ? SANS_JA : SANS_EN;
  const p = `pipe-${lang}-${theme}`;
  const t = lang === 'ja'
    ? {
      aria: 'Cerune コンパイラの 3 層構成（フロントエンド・ミドルエンド・バックエンド）と横断的な可観測性',
      caption: 'フロントエンドで意味を確定し、ミドルエンドの中間表現から各バックエンドへ分岐',
      feSub: 'フロントエンド',
      srcTitle: 'ソースコード',
      srcSub: '構文プロファイル対応',
      lexTitle: '字句解析 · 構文解析',
      lexSub: 'トークン列 → AST',
      semTitle: '意味解析 · 型検査',
      sem1: '• 名前解決 · 型推論',
      sem2: '• 評価順序の確定',
      sem3: '• ジェネリクス / enum 展開',
      feFoot: '全経路で共通の規則を適用',
      meSub: 'ミドルエンド',
      hir1: '• 解決済みの型・参照先・評価順',
      hir2: '• NodeId (#N) · Span を保持',
      mir1: '制御フロー（CFG）· 所有操作',
      mir2: '型付き・検証済みの中間表現',
      lowerMir: 'MIR へ復元',
      ssa1: 'ブロック引数による単一代入形式',
      ssa2: '明示的な最適化（--pass）',
      beSub: 'バックエンド（実行・コード生成・配布）',
      be1: 'HIR 直接実行 · イメージ',
      be2: 'バイトコード → VM',
      be3: '外部コード生成',
      be3CmdX: 106,
      be4: 'MIR 直接実行',
      be4Note: '（非 SSA のまま実行）',
      be4NoteX: 102,
      be5: 'x86-64 Native',
      be6: 'SSA 直接実行',
      be7: '配列並列計算',
      be7Note: 'CPU / GPU',
      be7NoteX: 96,
      obsText: ' — 3 層すべてを横断し、出力・停止理由・元の式（NodeId / Span）を読み取り専用で遡れる',
      obsFont: '12',
    }
    : {
      aria: 'Cerune compiler architecture split into Frontend, Middle-end, and Backend with cross-cutting observability',
      caption: 'Frontend fixes semantics; middle-end IR branches into every backend',
      feSub: 'Source → AST',
      srcTitle: 'Source code',
      srcSub: 'Syntax profiles supported',
      lexTitle: 'Lexing &amp; parsing',
      lexSub: 'Tokens → AST',
      semTitle: 'Semantics &amp; types',
      sem1: '• Name &amp; type resolution',
      sem2: '• Fixed evaluation order',
      sem3: '• Generics &amp; enum lowering',
      feFoot: 'Shared rules across all routes',
      meSub: 'IR &amp; passes',
      hir1: '• Resolved types &amp; eval order',
      hir2: '• Keeps NodeId (#N) &amp; Span',
      mir1: 'Control flow (CFG) &amp; ownership',
      mir2: 'Typed, validated middle IR',
      lowerMir: 'lower to MIR',
      ssa1: 'Block-argument SSA form',
      ssa2: 'Explicit opt passes (--pass)',
      beSub: 'Execution, codegen &amp; packaging',
      be1: 'Direct HIR &amp; images',
      be2: 'Bytecode → VM',
      be3: 'External codegen',
      be3CmdX: 118,
      be4: 'Direct MIR',
      be4Note: '(non-SSA)',
      be4NoteX: 86,
      be5: 'x86-64 Native',
      be6: 'Direct SSA',
      be7: 'Array compute',
      be7Note: 'CPU / GPU',
      be7NoteX: 108,
      obsText: ' — read-only traces map output, stop reasons &amp; instructions back to NodeId / Span',
      obsFont: '11.5',
    };

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 474" width="920" height="474" role="img" aria-label="${t.aria}">
  <defs>
    <linearGradient id="${p}-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${c.bg1}"/>
      <stop offset="100%" stop-color="${c.bg2}"/>
    </linearGradient>
    <linearGradient id="${p}-hub" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="${c.surfaceTint}"/>
      <stop offset="100%" stop-color="${c.surface}"/>
    </linearGradient>
    <marker id="${p}-arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 1 1.5 L 8.5 5 L 1 8.5 Z" fill="${c.flow}"/>
    </marker>
    <marker id="${p}-arr-m" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5.5" markerHeight="5.5" orient="auto">
      <path d="M 1 1.5 L 8.5 5 L 1 8.5 Z" fill="${c.inkMuted}"/>
    </marker>
  </defs>
  <style>
    .t-sans { font-family: ${sans}; }
    .t-mono { font-family: ${MONO}; }${animCss(p)}
  </style>

  <rect x="1" y="1" width="918" height="472" rx="16" fill="url(#${p}-bg)" stroke="${c.border}" stroke-width="1.2"/>

  <rect x="24" y="15" width="98" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
  <text x="73" y="30" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.pillText}">ARCHITECTURE</text>
  <text x="134" y="30" class="t-sans" font-size="12.5" font-weight="600" fill="${c.inkSub}">${t.caption}</text>

  <!-- ZONE 1: FRONTEND -->
  <rect x="24" y="48" width="188" height="356" rx="12" fill="${c.surfaceSubtle}" stroke="${c.border}" stroke-width="1.1"/>
  <path d="M 24 60 A 12 12 0 0 1 36 48 H 200 A 12 12 0 0 1 212 60 V 78 H 24 Z" fill="${c.surfaceTint}"/>
  <line x1="24" y1="78" x2="212" y2="78" stroke="${c.border}"/>
  <text x="36" y="67" class="t-mono" font-size="10.5" font-weight="700" fill="${c.accent}">FRONTEND</text>
  <text x="200" y="67" text-anchor="end" class="t-sans" font-size="11" font-weight="600" fill="${c.inkSub}">${t.feSub}</text>

  <g transform="translate(36, 94)">
    <rect x="0" y="0" width="164" height="58" rx="9" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="24" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.srcTitle}</text>
    <rect x="112" y="9" width="42" height="19" rx="5" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
    <text x="133" y="22" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="600" fill="${c.pillText}">.ceru</text>
    <text x="12" y="45" class="t-sans" font-size="10.5" fill="${c.inkMuted}">${t.srcSub}</text>
  </g>
  <line x1="118" y1="152" x2="118" y2="172" stroke="${c.flow}" stroke-width="1.6" marker-end="url(#${p}-arr)"/>

  <g transform="translate(36, 176)">
    <rect x="0" y="0" width="164" height="56" rx="9" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="24" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.lexTitle}</text>
    <text x="12" y="43" class="t-sans" font-size="11" fill="${c.inkMuted}">${t.lexSub}</text>
  </g>
  <line x1="118" y1="232" x2="118" y2="252" stroke="${c.flow}" stroke-width="1.6" marker-end="url(#${p}-arr)"/>

  <g transform="translate(36, 256)">
    <rect x="0" y="0" width="164" height="90" rx="9" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.semTitle}</text>
    <line x1="12" y1="32" x2="152" y2="32" stroke="${c.border}"/>
    <text x="12" y="49" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.sem1}</text>
    <text x="12" y="65" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.sem2}</text>
    <text x="12" y="81" class="t-sans" font-size="10" fill="${c.inkSub}">${t.sem3}</text>
  </g>

  <text x="118" y="378" text-anchor="middle" class="t-sans" font-size="10" fill="${c.inkMuted}">${t.feFoot}</text>

  <path d="M 200 300 H 221 Q 227 300 227 294 V 157 Q 227 151 233 151 H 251" fill="none" stroke="${c.borderStrong}" stroke-width="1.6"/>
  <path d="M 200 300 H 221 Q 227 300 227 294 V 157 Q 227 151 233 151 H 250" fill="none" stroke="${c.flow}" stroke-width="1.9" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <!-- ZONE 2: MIDDLE-END -->
  <rect x="242" y="48" width="226" height="356" rx="12" fill="${c.surfaceSubtle}" stroke="${c.accentBorder}" stroke-width="1.2"/>
  <path d="M 242 60 A 12 12 0 0 1 254 48 H 456 A 12 12 0 0 1 468 60 V 78 H 242 Z" fill="${c.surfaceTint}"/>
  <line x1="242" y1="78" x2="468" y2="78" stroke="${c.border}"/>
  <text x="254" y="67" class="t-mono" font-size="10.5" font-weight="700" fill="${c.accent}">MIDDLE-END</text>
  <text x="456" y="67" text-anchor="end" class="t-sans" font-size="11" font-weight="600" fill="${c.inkSub}">${t.meSub}</text>

  <g transform="translate(254, 88)">
    <rect x="0" y="0" width="202" height="126" rx="11" fill="url(#${p}-hub)" stroke="${c.accentBorder}" stroke-width="1.8"/>
    <rect x="12" y="10" width="90" height="19" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="57" y="23" text-anchor="middle" class="t-mono" font-size="9.5" font-weight="700" fill="${c.accentHigh}">SHARED CORE</text>
    ${fourStar(184, 19, 7.5, c.star, `${p}-twinkle`, 0.9)}

    <text x="12" y="49" class="t-sans" font-size="15.5" font-weight="700" fill="${c.ink}">Cerune IR (HIR)</text>
    <text x="12" y="68" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.hir1}</text>
    <text x="12" y="85" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.hir2}</text>
    <rect x="12" y="95" width="178" height="22" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="101" y="110" text-anchor="middle" class="t-mono" font-size="11" font-weight="600" fill="${c.kw}">cerune emit-ir</text>
  </g>

  <line x1="355" y1="214" x2="355" y2="225" stroke="${c.flow}" stroke-width="1.6" marker-end="url(#${p}-arr)"/>

  <g transform="translate(254, 228)">
    <rect x="0" y="0" width="202" height="68" rx="10" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="22" class="t-sans" font-size="13.5" font-weight="700" fill="${c.ink}">MIR</text>
    <text x="190" y="22" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">emit-mir</text>
    <line x1="12" y1="30" x2="190" y2="30" stroke="${c.border}"/>
    <text x="12" y="46" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.mir1}</text>
    <text x="12" y="61" class="t-sans" font-size="10" fill="${c.inkMuted}">${t.mir2}</text>
  </g>

  <line x1="322" y1="296" x2="322" y2="311" stroke="${c.flow}" stroke-width="1.6" marker-end="url(#${p}-arr)"/>
  <line x1="366" y1="314" x2="366" y2="299" stroke="${c.inkMuted}" stroke-width="1.3" stroke-dasharray="3 2" marker-end="url(#${p}-arr-m)"/>
  <text x="374" y="309" class="t-sans" font-size="9.5" fill="${c.inkMuted}">${t.lowerMir}</text>

  <g transform="translate(254, 314)">
    <rect x="0" y="0" width="202" height="76" rx="10" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="22" class="t-sans" font-size="13.5" font-weight="700" fill="${c.ink}">SSA</text>
    <text x="190" y="22" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">emit-mir --ssa</text>
    <line x1="12" y1="30" x2="190" y2="30" stroke="${c.border}"/>
    <text x="12" y="48" class="t-sans" font-size="10.5" fill="${c.inkSub}">${t.ssa1}</text>
    <text x="12" y="65" class="t-sans" font-size="10" fill="${c.inkMuted}">${t.ssa2}</text>
  </g>

  <!-- ZONE 3: BACKEND -->
  <rect x="498" y="48" width="398" height="356" rx="12" fill="${c.surfaceSubtle}" stroke="${c.border}" stroke-width="1.1"/>
  <path d="M 498 60 A 12 12 0 0 1 510 48 H 884 A 12 12 0 0 1 896 60 V 78 H 498 Z" fill="${c.surfaceTint}"/>
  <line x1="498" y1="78" x2="896" y2="78" stroke="${c.border}"/>
  <text x="510" y="67" class="t-mono" font-size="10.5" font-weight="700" fill="${c.accent}">BACKEND</text>
  <text x="884" y="67" text-anchor="end" class="t-sans" font-size="11" font-weight="600" fill="${c.inkSub}">${t.beSub}</text>

  <line x1="456" y1="107" x2="506" y2="107" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="151" x2="506" y2="151" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="195" x2="506" y2="195" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="239" x2="506" y2="239" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="283" x2="506" y2="283" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="327" x2="506" y2="327" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>
  <line x1="456" y1="371" x2="506" y2="371" stroke="${c.flow}" stroke-width="1.7" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <g transform="translate(510, 88)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be1}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">run · build / release ir</text>
  </g>

  <g transform="translate(510, 132)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be2}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">emit-bytecode · run-vm · build vm</text>
  </g>

  <g transform="translate(510, 176)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be3}</text>
    <text x="${t.be3CmdX}" y="23" class="t-mono" font-size="10" fill="${c.inkMuted}">emit-*</text>
    <rect x="172" y="8" width="36" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
    <text x="190" y="23" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.pillText}">C</text>
    <rect x="214" y="8" width="48" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
    <text x="238" y="23" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.pillText}">LLVM</text>
    <rect x="268" y="8" width="44" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
    <text x="290" y="23" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.pillText}">QBE</text>
    <rect x="318" y="8" width="44" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
    <text x="340" y="23" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.pillText}">WAT</text>
  </g>

  <g transform="translate(510, 220)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be4}</text>
    <text x="${t.be4NoteX}" y="23" class="t-sans" font-size="10.5" fill="${c.inkMuted}">${t.be4Note}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">run-mir</text>
  </g>

  <g transform="translate(510, 264)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be5}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">LIR · asm · obj → build/release</text>
  </g>

  <g transform="translate(510, 308)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be6}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">run-mir &lt;file&gt; --ssa</text>
  </g>

  <g transform="translate(510, 352)">
    <rect x="0" y="0" width="374" height="38" rx="8" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <text x="12" y="23" class="t-sans" font-size="12" font-weight="700" fill="${c.ink}">${t.be7}</text>
    <text x="${t.be7NoteX}" y="23" class="t-sans" font-size="10.5" fill="${c.inkMuted}">${t.be7Note}</text>
    <text x="362" y="23" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.kw}">compute · emit-wgsl</text>
  </g>

  <!-- Cross-cutting Observability -->
  <line x1="118" y1="420" x2="118" y2="407" stroke="${c.accent}" stroke-width="1.4" stroke-dasharray="3 2" marker-end="url(#${p}-arr)"/>
  <line x1="355" y1="420" x2="355" y2="407" stroke="${c.accent}" stroke-width="1.4" stroke-dasharray="3 2" marker-end="url(#${p}-arr)"/>
  <line x1="697" y1="420" x2="697" y2="407" stroke="${c.accent}" stroke-width="1.4" stroke-dasharray="3 2" marker-end="url(#${p}-arr)"/>

  <g transform="translate(24, 420)">
    <rect x="0" y="0" width="872" height="40" rx="10" fill="${c.hlFill}" stroke="${c.hlStroke}" stroke-dasharray="5 3"/>
    <rect x="12" y="9" width="114" height="22" rx="6" fill="${c.surface}" stroke="${c.accentBorder}"/>
    <text x="69" y="24" text-anchor="middle" class="t-mono" font-size="10.5" font-weight="700" fill="${c.accent}">OBSERVABILITY</text>
    <text x="138" y="25" class="t-sans" font-size="${t.obsFont}" fill="${c.ink}"><tspan class="t-mono" font-weight="700" fill="${c.accent}">observe · --trace</tspan>${t.obsText}</text>
  </g>
</svg>\n`;
}

function renderTrace(lang, theme) {
  const c = PALETTE[theme];
  const sans = lang === 'ja' ? SANS_JA : SANS_EN;
  const p = `trace-${lang}-${theme}`;
  const t = lang === 'ja'
    ? {
      aria: 'examples/hello.ceru の式が HIR を経て MIR/SSA・VM・Native・外部出力の各命令へ対応づく様子',
      caption: 'examples/hello.ceru の加算式が、HIR を経由して各実行経路の命令へどう対応づくかを追跡',
      c1Title: '1. ソース',
      c1Foot: 'Span: 元の式の位置を保持',
      c2Foot: 'NodeId: #5 · 解決済みの型: i64',
      c3Title: '3. 各経路の命令・出力',
      r2Title: 'VM バイトコード',
      r3Title: 'Native · 外部出力',
      c3Foot: 'どの経路からも #5 と Span を逆引き',
      badgeW: 110,
      badgeText: '出力一致: 42',
      footX: 132,
      footLead: 'HIR・MIR・SSA・VM・Native・外部コード生成で同じ結果 — 異常停止時も ',
      footMid: ' と ',
      footTail: ' で原因式を特定',
      footFont: '12',
    }
    : {
      aria: 'Tracing count + additional in examples/hello.ceru through Cerune IR (HIR) into MIR/SSA, VM bytecode, Native, and external codegen',
      caption: 'Trace count + additional in examples/hello.ceru through HIR into every route',
      c1Title: '1. Source',
      c1Foot: 'Span: preserves source range',
      c2Foot: 'NodeId: #5 · resolved type: i64',
      c3Title: '3. Route instructions',
      r2Title: 'VM bytecode',
      r3Title: 'Native &amp; codegen',
      c3Foot: 'Trace back to #5 &amp; Span from any route',
      badgeW: 126,
      badgeText: 'Same output: 42',
      footX: 148,
      footLead: 'Consistent across HIR, MIR, SSA, VM, Native &amp; codegen — stops also report ',
      footMid: ' &amp; ',
      footTail: '',
      footFont: '11.5',
    };

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 308" width="920" height="308" role="img" aria-label="${t.aria}">
  <defs>
    <linearGradient id="${p}-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${c.bg1}"/>
      <stop offset="100%" stop-color="${c.bg2}"/>
    </linearGradient>
    <marker id="${p}-arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 1 1.5 L 8.5 5 L 1 8.5 Z" fill="${c.flow}"/>
    </marker>
  </defs>
  <style>
    .t-sans { font-family: ${sans}; }
    .t-mono { font-family: ${MONO}; }${animCss(p)}
  </style>

  <rect x="1" y="1" width="918" height="306" rx="16" fill="url(#${p}-bg)" stroke="${c.border}" stroke-width="1.2"/>

  <rect x="24" y="16" width="106" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
  <text x="77" y="31" text-anchor="middle" class="t-mono" font-size="11" font-weight="700" fill="${c.pillText}">TRACEABILITY</text>
  <text x="142" y="31" class="t-sans" font-size="12.5" font-weight="600" fill="${c.inkSub}">${t.caption}</text>

  <!-- Card 1: Source -->
  <g transform="translate(24, 50)">
    <rect x="0" y="0" width="274" height="198" rx="12" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <path d="M 0 12 A 12 12 0 0 1 12 0 H 262 A 12 12 0 0 1 274 12 V 32 H 0 Z" fill="${c.surfaceSubtle}"/>
    <line x1="0" y1="32" x2="274" y2="32" stroke="${c.border}"/>
    <text x="14" y="21" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.c1Title}</text>
    <text x="260" y="21" text-anchor="end" class="t-mono" font-size="11" fill="${c.inkMuted}">examples/hello.ceru</text>

    <text x="14" y="58" class="t-mono" font-size="11.5" fill="${c.inkSub}">count: <tspan fill="${c.type}">i64</tspan> = <tspan fill="${c.val}">40</tspan>;</text>
    <text x="14" y="79" class="t-mono" font-size="11.5" fill="${c.inkSub}">additional: <tspan fill="${c.type}">i64</tspan> = <tspan fill="${c.val}">2</tspan>;</text>

    <rect x="8" y="92" width="258" height="28" rx="6" fill="${c.hlFill}" stroke="${c.hlStroke}" stroke-width="1.2"/>
    <text x="14" y="110" class="t-mono" font-size="11.5" fill="${c.ink}">total: <tspan fill="${c.type}">i64</tspan> = <tspan fill="${c.accent}" font-weight="700">count + additional</tspan>;</text>

    <text x="14" y="144" class="t-mono" font-size="11.5" fill="${c.inkSub}">print(total);</text>

    <line x1="14" y1="168" x2="260" y2="168" stroke="${c.border}"/>
    <text x="14" y="186" class="t-mono" font-size="10.5" fill="${c.inkMuted}">${t.c1Foot}</text>
  </g>

  <line x1="298" y1="156" x2="319" y2="156" stroke="${c.flow}" stroke-width="2" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <!-- Card 2: Cerune IR (HIR) -->
  <g transform="translate(323, 50)">
    <rect x="0" y="0" width="274" height="198" rx="12" fill="${c.surface}" stroke="${c.accentBorder}" stroke-width="1.4"/>
    <path d="M 0 12 A 12 12 0 0 1 12 0 H 262 A 12 12 0 0 1 274 12 V 32 H 0 Z" fill="${c.surfaceTint}"/>
    <line x1="0" y1="32" x2="274" y2="32" stroke="${c.border}"/>
    <text x="14" y="21" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">2. Cerune IR (HIR)</text>
    <text x="260" y="21" text-anchor="end" class="t-mono" font-size="11" fill="${c.accent}">emit-ir</text>

    <text x="14" y="58" class="t-mono" font-size="11.5" fill="${c.inkMuted}">#0 %count@0: i64 = 40</text>
    <text x="14" y="78" class="t-mono" font-size="11.5" fill="${c.inkMuted}">#2 %additional@1: i64 = 2</text>

    <rect x="8" y="92" width="258" height="58" rx="6" fill="${c.hlFill}" stroke="${c.hlStroke}" stroke-width="1.2"/>
    <text x="14" y="109" class="t-mono" font-size="11.5" fill="${c.ink}">#4 %total@2: <tspan fill="${c.type}">i64</tspan> =</text>
    <text x="14" y="126" class="t-mono" font-size="11.5" fill="${c.accent}" font-weight="700">  #5 add.i64<tspan fill="${c.ink}" font-weight="400">(#6 %count@0,</tspan></text>
    <text x="14" y="142" class="t-mono" font-size="11.5" fill="${c.ink}">             #7 %additional@1)</text>

    <line x1="14" y1="168" x2="260" y2="168" stroke="${c.border}"/>
    <text x="14" y="186" class="t-mono" font-size="10.5" fill="${c.accent}">${t.c2Foot}</text>
  </g>

  <line x1="597" y1="156" x2="618" y2="156" stroke="${c.flow}" stroke-width="2" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <!-- Card 3: Route Instructions -->
  <g transform="translate(622, 50)">
    <rect x="0" y="0" width="274" height="198" rx="12" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <path d="M 0 12 A 12 12 0 0 1 12 0 H 262 A 12 12 0 0 1 274 12 V 32 H 0 Z" fill="${c.surfaceSubtle}"/>
    <line x1="0" y1="32" x2="274" y2="32" stroke="${c.border}"/>
    <text x="14" y="21" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.c3Title}</text>
    <text x="260" y="21" text-anchor="end" class="t-mono" font-size="11" fill="${c.inkMuted}">observe / emit-*</text>

    <rect x="10" y="39" width="254" height="36" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="18" y="52" class="t-sans" font-size="10.5" font-weight="700" fill="${c.ink}">MIR / SSA</text>
    <text x="256" y="52" text-anchor="end" class="t-mono" font-size="10" fill="${c.inkMuted}">emit-mir --ssa</text>
    <text x="18" y="67" class="t-mono" font-size="11" fill="${c.ink}">binary.Add …  <tspan fill="${c.accent}" font-weight="700">; hir=#5</tspan></text>

    <rect x="10" y="81" width="254" height="36" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="18" y="94" class="t-sans" font-size="10.5" font-weight="700" fill="${c.ink}">${t.r2Title}</text>
    <text x="256" y="94" text-anchor="end" class="t-mono" font-size="10" fill="${c.inkMuted}">emit-bytecode</text>
    <text x="18" y="109" class="t-mono" font-size="11" fill="${c.ink}">0006  <tspan fill="${c.kw}" font-weight="600">add.i64</tspan>  <tspan fill="${c.accent}" font-weight="700">; #5</tspan></text>

    <rect x="10" y="123" width="254" height="36" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="18" y="136" class="t-sans" font-size="10.5" font-weight="700" fill="${c.ink}">${t.r3Title}</text>
    <text x="256" y="136" text-anchor="end" class="t-mono" font-size="10" fill="${c.inkMuted}">observe · trace</text>
    <text x="18" y="151" class="t-mono" font-size="10.5" fill="${c.ink}">LIR/ASM/Obj · C/LLVM/QBE/WAT</text>

    <line x1="14" y1="168" x2="260" y2="168" stroke="${c.border}"/>
    <text x="14" y="186" class="t-mono" font-size="10.2" fill="${c.inkMuted}">${t.c3Foot}</text>
  </g>

  <g transform="translate(24, 260)">
    <rect x="0" y="0" width="872" height="34" rx="9" fill="${c.surfaceSubtle}" stroke="${c.border}"/>
    <rect x="10" y="6" width="${t.badgeW}" height="22" rx="6" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="${10 + t.badgeW / 2}" y="21" text-anchor="middle" class="t-mono" font-size="11.5" font-weight="700" fill="${c.accentHigh}">${t.badgeText}</text>
    <text x="${t.footX}" y="21" class="t-sans" font-size="${t.footFont}" fill="${c.inkSub}">${t.footLead}<tspan class="t-mono" fill="${c.accent}">node</tspan>${t.footMid}<tspan class="t-mono" fill="${c.accent}">bytes</tspan>${t.footTail}</text>
  </g>
</svg>\n`;
}

function renderSyntax(lang, theme) {
  const c = PALETTE[theme];
  const sans = lang === 'ja' ? SANS_JA : SANS_EN;
  const p = `syn-${lang}-${theme}`;
  const t = lang === 'ja'
    ? {
      aria: 'Cerune 構文プロファイルの仕組み。Cerune.toml の syntax テーブルで各項目を独立に設定でき、どの組合せでも同一の Cerune IR（HIR）になる',
      caption: '[syntax] の各項目を独立に組み合わせて表記を統一 — どの組合せでも意味と IR は同一',
      c1Title: '1. 項目ごとの設定',
      devLabel: '開発版で選択できる追加項目',
      c1Foot: '※ ハイライトは既定値（プロジェクト単位で自由に組合せ可）',
      c2Title: '2. 表記の例',
      c2Sub: '組合せの一部',
      ex4Note: '＋ if (x) / if x・波括弧 / 字下げなども独立に指定',
      c2Foot: '…など各項目の組合せに応じた表記を受付・整形',
      c3Title: '同一の Cerune IR',
      c3Sub: 'どの組合せも 1 つの HIR へ',
      chk1: ' 同じ型推論・型検査',
      chk2: ' 同じ評価順序・命令列',
      chk3Pre: ' ',
      chk3Post: ' で変換',
    }
    : {
      aria: 'Cerune syntax profiles: configure each [syntax] rule independently and lower every combination to the same Cerune IR (HIR)',
      caption: 'Configure each [syntax] rule independently — every combination lowers to one HIR',
      c1Title: '1. Per-rule config',
      devLabel: 'Additional rules in development build',
      c1Foot: 'Highlighted = defaults (freely combinable per project)',
      c2Title: '2. Example spellings',
      c2Sub: 'a few combinations',
      ex4Note: '+ if (x) / if x, braces / indent, etc.',
      c2Foot: '…accepts &amp; formats any rule combination',
      c3Title: 'Single Cerune IR',
      c3Sub: 'All spellings share one HIR',
      chk1: ' Same typing &amp; inference',
      chk2: ' Same evaluation order',
      chk3Pre: ' Convert via ',
      chk3Post: '',
    };

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 296" width="920" height="296" role="img" aria-label="${t.aria}">
  <defs>
    <linearGradient id="${p}-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${c.bg1}"/>
      <stop offset="100%" stop-color="${c.bg2}"/>
    </linearGradient>
    <linearGradient id="${p}-hub" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="${c.surfaceTint}"/>
      <stop offset="100%" stop-color="${c.surface}"/>
    </linearGradient>
    <marker id="${p}-arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto">
      <path d="M 1 1.5 L 8.5 5 L 1 8.5 Z" fill="${c.flow}"/>
    </marker>
  </defs>
  <style>
    .t-sans { font-family: ${sans}; }
    .t-mono { font-family: ${MONO}; }${animCss(p)}
  </style>

  <rect x="1" y="1" width="918" height="294" rx="16" fill="url(#${p}-bg)" stroke="${c.border}" stroke-width="1.2"/>

  <rect x="24" y="16" width="122" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
  <text x="85" y="31" text-anchor="middle" class="t-mono" font-size="11" font-weight="700" fill="${c.pillText}">SYNTAX PROFILE</text>
  <text x="158" y="31" class="t-sans" font-size="12" font-weight="600" fill="${c.inkSub}">${t.caption}</text>

  <!-- Col 1: Independent Axes -->
  <g transform="translate(24, 50)">
    <rect x="0" y="0" width="318" height="226" rx="12" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <path d="M 0 12 A 12 12 0 0 1 12 0 H 306 A 12 12 0 0 1 318 12 V 32 H 0 Z" fill="${c.surfaceSubtle}"/>
    <line x1="0" y1="32" x2="318" y2="32" stroke="${c.border}"/>
    <text x="14" y="21" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.c1Title}</text>
    <text x="304" y="21" text-anchor="end" class="t-mono" font-size="10.5" fill="${c.inkMuted}">Cerune.toml [syntax]</text>

    <text x="14" y="57" class="t-mono" font-size="11" font-weight="700" fill="${c.kw}">let</text>
    <rect x="110" y="42" width="62" height="22" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="141" y="57" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">optional</text>
    <rect x="177" y="42" width="62" height="22" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="208" y="57" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">required</text>
    <rect x="244" y="42" width="64" height="22" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="276" y="57" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">forbidden</text>

    <text x="14" y="87" class="t-mono" font-size="11" font-weight="700" fill="${c.kw}">infer</text>
    <rect x="110" y="72" width="62" height="22" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="141" y="87" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">optional</text>
    <rect x="177" y="72" width="62" height="22" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="208" y="87" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">required</text>
    <rect x="244" y="72" width="64" height="22" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="276" y="87" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">forbidden</text>

    <line x1="14" y1="104" x2="304" y2="104" stroke="${c.border}" stroke-dasharray="3 3"/>
    <text x="14" y="118" class="t-sans" font-size="10" font-weight="600" fill="${c.inkMuted}">${t.devLabel}</text>

    <text x="14" y="140" class="t-mono" font-size="10.5" font-weight="700" fill="${c.inkSub}">conditions</text>
    <rect x="110" y="126" width="48" height="21" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="134" y="140" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">either</text>
    <rect x="163" y="126" width="94" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="210" y="140" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">parenthesized</text>
    <rect x="262" y="126" width="46" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="285" y="140" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">bare</text>

    <text x="14" y="168" class="t-mono" font-size="10.5" font-weight="700" fill="${c.inkSub}">blocks</text>
    <rect x="110" y="154" width="62" height="21" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="141" y="168" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">either</text>
    <rect x="177" y="154" width="62" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="208" y="168" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">braces</text>
    <rect x="244" y="154" width="64" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="276" y="168" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">indent</text>

    <text x="12" y="196" class="t-mono" font-size="9.8" font-weight="700" fill="${c.inkSub}">function_bodies</text>
    <rect x="110" y="182" width="50" height="21" rx="5" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="135" y="196" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">either</text>
    <rect x="165" y="182" width="52" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="191" y="196" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">block</text>
    <rect x="222" y="182" width="86" height="21" rx="5" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="265" y="196" text-anchor="middle" class="t-mono" font-size="10" fill="${c.inkSub}">expression</text>

    <text x="14" y="217" class="t-sans" font-size="9.8" fill="${c.inkMuted}">${t.c1Foot}</text>
  </g>

  <line x1="342" y1="163" x2="364" y2="163" stroke="${c.flow}" stroke-width="2" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <!-- Col 2: Examples of Combined Spellings -->
  <g transform="translate(368, 50)">
    <rect x="0" y="0" width="292" height="226" rx="12" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <path d="M 0 12 A 12 12 0 0 1 12 0 H 280 A 12 12 0 0 1 292 12 V 32 H 0 Z" fill="${c.surfaceSubtle}"/>
    <line x1="0" y1="32" x2="292" y2="32" stroke="${c.border}"/>
    <text x="14" y="21" class="t-sans" font-size="12.5" font-weight="700" fill="${c.ink}">${t.c2Title}</text>
    <text x="278" y="21" text-anchor="end" class="t-sans" font-size="11" fill="${c.inkMuted}">${t.c2Sub}</text>

    <rect x="12" y="40" width="268" height="32" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="20" y="60" class="t-mono" font-size="10.5" fill="${c.ink}">message<tspan fill="${c.accent}" font-weight="700">: =</tspan> <tspan fill="${c.val}">"Hello, Cerune!"</tspan>;</text>

    <rect x="12" y="78" width="268" height="32" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="20" y="98" class="t-mono" font-size="10.5" fill="${c.ink}"><tspan fill="${c.accent}" font-weight="700">let</tspan> message<tspan fill="${c.accent}" font-weight="700">: =</tspan> <tspan fill="${c.val}">"Hello, Cerune!"</tspan>;</text>

    <rect x="12" y="116" width="268" height="32" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="20" y="136" class="t-mono" font-size="10.5" fill="${c.ink}"><tspan fill="${c.accent}" font-weight="700">let</tspan> message: <tspan fill="${c.accent}" font-weight="700">infer</tspan> = <tspan fill="${c.val}">"Hello, Cerune!"</tspan>;</text>

    <rect x="12" y="154" width="268" height="42" rx="6" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="20" y="171" class="t-mono" font-size="10.5" fill="${c.ink}"><tspan fill="${c.kw}">fn</tspan> double(n: <tspan fill="${c.type}">i64</tspan>) -&gt; <tspan fill="${c.type}">i64</tspan> <tspan fill="${c.accent}" font-weight="700">=&gt;</tspan> n * 2;</text>
    <text x="20" y="188" class="t-sans" font-size="10" fill="${c.inkMuted}">${t.ex4Note}</text>

    <text x="146" y="215" text-anchor="middle" class="t-sans" font-size="10.5" fill="${c.inkMuted}">${t.c2Foot}</text>
  </g>

  <line x1="660" y1="163" x2="682" y2="163" stroke="${c.flow}" stroke-width="2" class="${p}-flow" marker-end="url(#${p}-arr)"/>

  <!-- Col 3: Unified IR Hub -->
  <g transform="translate(686, 50)">
    <rect x="0" y="0" width="210" height="226" rx="14" fill="url(#${p}-hub)" stroke="${c.accentBorder}" stroke-width="2"/>
    <rect x="14" y="14" width="124" height="22" rx="6" fill="${c.accentLow}" stroke="${c.accentBorder}"/>
    <text x="76" y="29" text-anchor="middle" class="t-mono" font-size="10" font-weight="700" fill="${c.accentHigh}">SINGLE SEMANTICS</text>
    ${fourStar(188, 25, 7.5, c.star, `${p}-twinkle`, 0.9)}

    <text x="14" y="64" class="t-sans" font-size="15.5" font-weight="700" fill="${c.ink}">${t.c3Title}</text>
    <text x="14" y="83" class="t-sans" font-size="11" fill="${c.accent}">${t.c3Sub}</text>
    <line x1="14" y1="96" x2="196" y2="96" stroke="${c.border}"/>

    <text x="14" y="119" class="t-sans" font-size="11.5" fill="${c.inkSub}"><tspan fill="${c.accent}" font-weight="700">✓</tspan>${t.chk1}</text>
    <text x="14" y="143" class="t-sans" font-size="11.5" fill="${c.inkSub}"><tspan fill="${c.accent}" font-weight="700">✓</tspan>${t.chk2}</text>
    <text x="14" y="167" class="t-sans" font-size="11.5" fill="${c.inkSub}"><tspan fill="${c.accent}" font-weight="700">✓</tspan>${t.chk3Pre}<tspan class="t-mono" font-size="11" fill="${c.kw}">cerune fmt</tspan>${t.chk3Post}</text>

    <rect x="14" y="184" width="182" height="28" rx="7" fill="${c.codeBg}" stroke="${c.border}"/>
    <text x="105" y="202" text-anchor="middle" class="t-mono" font-size="10.5" fill="${c.inkMuted}">cerune fmt --let show …</text>
  </g>
</svg>\n`;
}

function renderBento(lang, theme) {
  const c = PALETTE[theme];
  const sans = lang === 'ja' ? SANS_JA : SANS_EN;
  const p = `bento-${lang}-${theme}`;
  const icons = [
    `<path d="M4 7h12M4 12h16M4 17h9" stroke="${c.accent}" stroke-width="1.8" stroke-linecap="round"/><path d="M16 14l3 3-3 3" stroke="${c.brand1}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>`,
    `<path d="M6 18L12 6l6 12" stroke="${c.accent}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 13h6" stroke="${c.brand1}" stroke-width="1.8" stroke-linecap="round"/>`,
    `<rect x="4" y="4" width="7" height="7" rx="2" stroke="${c.accent}" stroke-width="1.7" fill="none"/><rect x="13" y="13" width="7" height="7" rx="2" stroke="${c.brand1}" stroke-width="1.7" fill="none"/><path d="M11 7.5h4.5a1.5 1.5 0 0 1 1.5 1.5V13" stroke="${c.inkMuted}" stroke-width="1.5" fill="none"/>`,
    `<rect x="3.5" y="5" width="4.5" height="14" rx="1.5" stroke="${c.accent}" stroke-width="1.6" fill="none"/><rect x="10" y="5" width="4.5" height="14" rx="1.5" stroke="${c.brand1}" stroke-width="1.6" fill="none"/><rect x="16.5" y="5" width="4.5" height="14" rx="1.5" stroke="${c.accent}" stroke-width="1.6" fill="none"/>`,
    `<ellipse cx="12" cy="6.5" rx="7" ry="2.8" stroke="${c.accent}" stroke-width="1.7" fill="none"/><path d="M5 6.5v11c0 1.55 3.13 2.8 7 2.8s7-1.25 7-2.8v-11" stroke="${c.accent}" stroke-width="1.7" fill="none"/><path d="M5 12c0 1.55 3.13 2.8 7 2.8s7-1.25 7-2.8" stroke="${c.brand1}" stroke-width="1.5" fill="none"/>`,
    `<circle cx="7" cy="7" r="2.2" fill="${c.accent}"/><circle cx="17" cy="7" r="2.2" fill="${c.brand1}"/><circle cx="7" cy="17" r="2.2" fill="${c.brand1}"/><circle cx="17" cy="17" r="2.2" fill="${c.accent}"/><path d="M9.5 7h5M9.5 17h5M7 9.5v5M17 9.5v5" stroke="${c.inkMuted}" stroke-width="1.4"/>`,
  ];

  const meta = lang === 'ja'
    ? {
      aria: 'Cerune の 6 つのプログラミングパラダイム',
      caption: '問題に合う考え方を 1 つのプログラムの中で自然に組み合わせられる',
      descSize: '12',
      cards: [
        { title: '命令型・手続き型', tag: 'mut / for', line1: 'mut の値をループで更新し、', line2: '手順を関数にまとめる' },
        { title: '関数型・式指向', tag: 'fn / match', line1: '関数やクロージャを渡し、', line2: 'if 式や match 式で値を選ぶ' },
        { title: 'オブジェクト指向の考え方', tag: 'type / fn / ドット記法', line1: '名前付きの型でデータを表し、', line2: '関数やドット記法で操作する' },
        { title: 'データ指向', tag: 'borrow / [T]', line1: '項目ごとに配列を持ち、', line2: '必要な範囲を borrow で読む' },
        { title: '宣言的な問い合わせ', tag: 'std:db / SQLite', line1: 'SQLite に SQL を渡し、', line2: '必要な行と順序を指定する' },
        { title: '並行処理・並列計算', tag: '通信 / compute · WGSL', line1: '通信の開始後に結果を受け取り、', line2: '独立な要素には同じ関数を並列適用' },
      ],
    }
    : {
      aria: 'Six programming paradigms supported in Cerune',
      caption: 'Combine multiple programming paradigms cleanly in the same program',
      descSize: '11.5',
      cards: [
        { title: 'Imperative &amp; procedural', tag: 'mut / for', line1: 'Update mut bindings in loops and', line2: 'organize steps into functions' },
        { title: 'Functional &amp; expression', tag: 'fn / match', line1: 'Pass functions or closures and pick', line2: 'values with if or match expressions' },
        { title: 'Object-oriented design', tag: 'type / fn / dot call', line1: 'Model data as named types and act', line2: 'via functions or dot notation (dev)' },
        { title: 'Data-oriented', tag: 'borrow / [T]', line1: 'Store columns in arrays and read', line2: 'ranges safely with borrow' },
        { title: 'Declarative queries', tag: 'std:db / SQLite', line1: 'Query SQLite via std:db specifying', line2: 'the rows and ordering you need' },
        { title: 'Concurrency &amp; parallel', tag: 'network / compute · WGSL', line1: 'Start network ops with cancellation;', line2: 'run array compute across CPU / GPU' },
      ],
    };

  const cardSvg = meta.cards.map((card, idx) => {
    const col = idx % 3;
    const row = Math.floor(idx / 3);
    const x = 24 + col * 296;
    const y = 50 + row * 120;
    return `  <g transform="translate(${x}, ${y})">
    <rect x="0" y="0" width="280" height="106" rx="12" fill="${c.surface}" stroke="${c.border}" stroke-width="1.2"/>
    <rect x="14" y="14" width="34" height="34" rx="8" fill="${c.surfaceTint}" stroke="${c.pillBorder}"/>
    <g transform="translate(19, 19)">${icons[idx]}</g>
    <text x="58" y="29" class="t-sans" font-size="13" font-weight="700" fill="${c.ink}">${card.title}</text>
    <text x="58" y="46" class="t-mono" font-size="10.5" font-weight="600" fill="${c.accent}">${card.tag}</text>
    <line x1="14" y1="58" x2="266" y2="58" stroke="${c.border}" opacity="0.65"/>
    <text x="16" y="77" class="t-sans" font-size="${meta.descSize}" fill="${c.inkSub}">${card.line1}</text>
    <text x="16" y="95" class="t-sans" font-size="${meta.descSize}" fill="${c.inkSub}">${card.line2}</text>
  </g>`;
  }).join('\n');

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 294" width="920" height="294" role="img" aria-label="${meta.aria}">
  <defs>
    <linearGradient id="${p}-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${c.bg1}"/>
      <stop offset="100%" stop-color="${c.bg2}"/>
    </linearGradient>
  </defs>
  <style>
    .t-sans { font-family: ${sans}; }
    .t-mono { font-family: ${MONO}; }
  </style>
  <rect x="1" y="1" width="918" height="292" rx="16" fill="url(#${p}-bg)" stroke="${c.border}" stroke-width="1.2"/>
  <rect x="24" y="16" width="124" height="22" rx="6" fill="${c.pillBg}" stroke="${c.pillBorder}"/>
  <text x="86" y="31" text-anchor="middle" class="t-mono" font-size="11" font-weight="700" fill="${c.pillText}">MULTI-PARADIGM</text>
  <text x="160" y="31" class="t-sans" font-size="12.5" font-weight="600" fill="${c.inkSub}">${meta.caption}</text>
${cardSvg}
</svg>\n`;
}

function renderDivider(theme) {
  const c = PALETTE[theme];
  const p = `div-${theme}`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 28" width="920" height="28" role="presentation" aria-hidden="true">
  <defs>
    <linearGradient id="${p}-l" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="${c.border}" stop-opacity="0"/>
      <stop offset="65%" stop-color="${c.borderStrong}" stop-opacity="0.7"/>
      <stop offset="100%" stop-color="${c.accentBorder}" stop-opacity="0.9"/>
    </linearGradient>
    <linearGradient id="${p}-r" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="${c.accentBorder}" stop-opacity="0.9"/>
      <stop offset="35%" stop-color="${c.borderStrong}" stop-opacity="0.7"/>
      <stop offset="100%" stop-color="${c.border}" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <style>${animCss(p)}
  </style>
  <line x1="28" y1="14" x2="424" y2="14" stroke="url(#${p}-l)" stroke-width="1.2"/>
  <line x1="496" y1="14" x2="892" y2="14" stroke="url(#${p}-r)" stroke-width="1.2"/>
  <circle cx="439" cy="14" r="2" fill="${c.brand1}" opacity="0.75"/>
  ${fourStar(460, 14, 8.5, c.star, `${p}-twinkle`, 0.95)}
  <circle cx="481" cy="14" r="2" fill="${c.brand1}" opacity="0.75"/>
</svg>\n`;
}

function buildAllSvgs() {
  const files = new Map();
  for (const lang of ['ja', 'en']) {
    for (const theme of ['light', 'dark']) {
      files.set(`pipeline.${lang}.${theme}.svg`, renderPipeline(lang, theme));
      files.set(`trace-hello.${lang}.${theme}.svg`, renderTrace(lang, theme));
      files.set(`syntax-profile.${lang}.${theme}.svg`, renderSyntax(lang, theme));
      files.set(`paradigms-bento.${lang}.${theme}.svg`, renderBento(lang, theme));
    }
  }
  for (const theme of ['light', 'dark']) {
    files.set(`divider.${theme}.svg`, renderDivider(theme));
  }
  return files;
}

function syncOrCheck(outDir, checkOnly) {
  const expected = buildAllSvgs();
  const mismatches = [];

  if (!checkOnly) {
    fs.mkdirSync(outDir, { recursive: true });
  }

  for (const [name, content] of expected) {
    const filePath = path.join(outDir, name);
    if (checkOnly) {
      if (!fs.existsSync(filePath)) {
        mismatches.push(`missing: ${name}`);
      } else {
        const actual = fs.readFileSync(filePath, 'utf8');
        if (actual !== content) {
          mismatches.push(`out-of-date: ${name}`);
        }
      }
    } else {
      fs.writeFileSync(filePath, content, 'utf8');
    }
  }

  if (fs.existsSync(outDir)) {
    for (const entry of fs.readdirSync(outDir)) {
      if (entry.endsWith('.svg') && !expected.has(entry)) {
        mismatches.push(`unexpected: ${entry}`);
      }
    }
  }

  return { count: expected.size, mismatches };
}

if (require.main === module) {
  const checkOnly = process.argv.includes('--check');
  const root = path.resolve(__dirname, '..');
  const outDir = path.join(root, 'docs', 'images', 'readme');
  const { count, mismatches } = syncOrCheck(outDir, checkOnly);
  if (checkOnly) {
    for (const msg of mismatches) console.error(msg);
    console.log(`README SVGs: ${count} checked, ${mismatches.length} mismatches`);
    process.exitCode = mismatches.length ? 1 : 0;
  } else {
    console.log(`Generated ${count} README SVGs in ${path.relative(root, outDir)}`);
  }
}

module.exports = { buildAllSvgs, syncOrCheck };

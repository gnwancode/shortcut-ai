/**
 * Shortcut AI — Result Widget Logic
 * Handles streaming AI response display with rich markdown rendering.
 */

let fullText = '';
let startTime = 0;
let streamController = null;
let autoPasteEnabled = false;
let lastActionData = null;
let newContentBtn = null;
let initialAnswer = '';
let followUpTurns = [];
let lastDoneMeta = null;
let followUpController = null;
let followUpQuestion = '';
let turnAnswer = '';
let lastUsage = null;

function isNearBottom() {
  const el = document.getElementById('resultContent');
  if (!el) return true;
  return el.scrollHeight - el.scrollTop - el.clientHeight < 80;
}

function showNewContent() {
  if (newContentBtn) newContentBtn.style.display = 'inline-flex';
}

function hideNewContent() {
  if (newContentBtn) newContentBtn.style.display = 'none';
}

const ACTION_META = {
  translate: { icon: '🌐', name: 'Terjemahkan' },
  explain: { icon: '📖', name: 'Jelaskan' },
  summarize: { icon: '📝', name: 'Ringkas' },
  fix_writing: { icon: '✍️', name: 'Perbaiki Tulisan' },
  explain_code: { icon: '🐛', name: 'Jelaskan Kode' },
  review_code: { icon: '🔍', name: 'Review Kode' },
  describe_image: { icon: '🖼️', name: 'Jelaskan Gambar' },
  ocr: { icon: '📄', name: 'Ekstrak Teks' },
  ask_ai: { icon: '💬', name: 'Tanya AI' },
};

// --- Init ---
document.addEventListener('DOMContentLoaded', async () => {
  // Register IPC listeners BEFORE any async ops (prevents race condition)
  window.shortcutAI.onActionData((data) => {
    startStreaming(data);
  });
  window.shortcutAI.onScreenAction((data) => {
    startStreaming(data);
  });

  // The result window is created on demand; if the event fired before this
  // listener existed, pick the pending payload up here.
  setTimeout(async () => {
    if (streamController) return;
    try {
      const pendingScreen = await window.shortcutAI.getScreenActionPayload?.();
      const pending = pendingScreen || (await window.shortcutAI.getActionPayload?.());
      if (pending && pending.action_id) startStreaming(pending);
    } catch (_) {
      /* nothing pending */
    }
  }, 150);

  await initAPI();

  // Check auto-paste setting
  try {
    autoPasteEnabled = await window.shortcutAI.getAutoPaste();
  } catch (e) {
    autoPasteEnabled = false;
  }

  // Controls
  document.getElementById('closeBtn').addEventListener('click', () => {
    if (streamController) streamController.abort();
    window.shortcutAI.closeWindow();
  });

  document.getElementById('pinBtn').addEventListener('click', () => {
    window.shortcutAI.togglePin();
  });

  window.shortcutAI.onPinState((isPinned) => {
    const pinBtn = document.getElementById('pinBtn');
    pinBtn.textContent = isPinned ? '●' : '⌖';
    pinBtn.style.background = isPinned ? 'var(--accent-subtle)' : 'transparent';
  });

  document.getElementById('copyBtn').addEventListener('click', copyResult);
  document.getElementById('exportBtn').addEventListener('click', exportResult);

  newContentBtn = document.getElementById('newContentBtn');
  newContentBtn?.addEventListener('click', () => {
    const el = document.getElementById('resultContent');
    el.scrollTop = el.scrollHeight;
    hideNewContent();
  });
  document.getElementById('resultContent').addEventListener('scroll', () => {
    if (isNearBottom()) hideNewContent();
  });

  const followUpInput = document.getElementById('followUpInput');
  document.getElementById('followUpSend')?.addEventListener('click', sendFollowUp);
  followUpInput?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      sendFollowUp();
    }
  });

  // Open links through the OS browser (never a child webview) and only for
  // http(s) / mailto URLs.
  document.getElementById('resultContent').addEventListener('click', (event) => {
    const link = event.target.closest('a[data-href]');
    if (!link) return;
    event.preventDefault();
    const url = link.getAttribute('data-href');
    if (url) window.shortcutAI.openExternal(url);
  });
  document.getElementById('stopBtn')?.addEventListener('click', () => {
    if (followUpController) {
      stopFollowUp();
      return;
    }
    if (streamController) {
      streamController.abort();
      showError('Dibatalkan. Klik Coba lagi untuk mengulang.');
    }
  });

  // ESC to close
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (streamController) streamController.abort();
      window.shortcutAI.closeWindow();
    }
    // Ctrl+C to copy
    if ((e.ctrlKey || e.metaKey) && e.key === 'c' && !window.getSelection().toString()) {
      copyResult();
    }
    // Ctrl+S to export
    if ((e.ctrlKey || e.metaKey) && e.key === 's' && fullText) {
      e.preventDefault();
      exportResult();
    }
  });
});

// --- Start Streaming ---
function startStreaming(actionData) {
  // Never let a previous stream/follow-up keep appending into the new answer.
  if (followUpController) {
    try { followUpController.abort(); } catch (_) {}
    followUpController = null;
  }
  if (streamController) {
    try { streamController.abort(); } catch (_) {}
    streamController = null;
  }
  lastActionData = actionData;
  const resultContent = document.getElementById('resultContent');
  const resultFooter = document.getElementById('resultFooter');
  const resultActionIcon = document.getElementById('resultActionIcon');
  const resultActionName = document.getElementById('resultActionName');
  hideNewContent();

  // Set header. Screen actions carry their own label (app · window title).
  const meta = actionData.screen
    ? { icon: actionData.action_icon || '🖥️', name: actionData.action_name || 'Layar' }
    : ACTION_META[actionData.action_id] || { icon: '⚡', name: actionData.action_id };
  resultActionIcon.textContent = meta.icon;
  resultActionName.textContent = meta.name;
  document.getElementById('resultProvider').textContent = actionData.screen
    ? (actionData.app_label ? ` · ${actionData.app_label}` : '')
    : (actionData.provider ? ` · ${actionData.provider}` : '');

  // Reset
  fullText = '';
  initialAnswer = '';
  followUpTurns = [];
  lastDoneMeta = null;
  followUpController = null;
  followUpQuestion = '';
  turnAnswer = '';
  lastUsage = null;
  hideFollowUpRow();
  setFollowUpBusy(false);
  startTime = Date.now();
  resultContent.innerHTML = '<span class="typing-cursor"></span>';
  resultFooter.style.display = 'none';
  const stopBtn = document.getElementById('stopBtn');
  if (stopBtn) stopBtn.style.display = 'inline-flex';
  const copyBtn = document.getElementById('copyBtn');
  const exportBtn = document.getElementById('exportBtn');
  if (copyBtn) copyBtn.style.display = 'none';
  if (exportBtn) exportBtn.style.display = 'none';

  const onChunk = (chunk) => {
    fullText += chunk;
    // Hard cap mirrors api.js — stop early instead of OOM + O(N²) re-render.
    if (fullText.length > 200000) {
      fullText = fullText.slice(0, 200000);
      renderMarkdown(fullText, false);
      if (streamController) streamController.abort();
      showError('Jawaban dipotong: melebihi batas 200.000 karakter.');
      return;
    }
    scheduleRender();
  };

  const onDone = (event) => {
    const stopBtn = document.getElementById('stopBtn');
    if (stopBtn) stopBtn.style.display = 'none';
    const copyBtn = document.getElementById('copyBtn');
    const exportBtn = document.getElementById('exportBtn');
    if (copyBtn) copyBtn.style.display = 'inline-flex';
    if (exportBtn) exportBtn.style.display = 'inline-flex';
    renderMarkdown(fullText, false);
    showFooter();
    initialAnswer = fullText;
    lastDoneMeta = event || null;
    lastUsage = event?.usage || null;
    showFollowUpRow();
    // Auto-paste if enabled. The text is copied first, then Ctrl+V is sent to
    // the window that was focused before the popup opened.
    if (autoPasteEnabled && fullText.trim()) {
      setTimeout(() => {
        window.shortcutAI.pasteToActiveWindow(fullText);
      }, 300);
    }
  };

  const onError = (error) => {
    const stopBtn = document.getElementById('stopBtn');
    if (stopBtn) stopBtn.style.display = 'none';
    hideFollowUpRow();
    showError(error.message);
  };

  if (actionData.screen) {
    // The screen context and screenshot stay in Rust; the result page only
    // streams the answer.
    streamController = executeScreenActionStream(actionData, onChunk, onDone, onError);
  } else {
    streamController = executeActionStream(
      {
        action_id: actionData.action_id,
        content: actionData.content,
        image_base64: actionData.image_base64,
        image_mime_type: actionData.image_mime_type,
        target_lang: actionData.target_lang,
        user_prompt: actionData.user_prompt,
      },
      onChunk,
      onDone,
      onError
    );
  }
}

// --- Follow-up --------------------------------------------------------------

function showFollowUpRow() {
  const row = document.getElementById('followUpRow');
  if (row) row.style.display = 'flex';
  document.querySelector('.result-shell')?.classList.add('has-followup');
}

function hideFollowUpRow() {
  const row = document.getElementById('followUpRow');
  if (row) row.style.display = 'none';
  document.querySelector('.result-shell')?.classList.remove('has-followup');
}

function setFollowUpBusy(busy) {
  const input = document.getElementById('followUpInput');
  const send = document.getElementById('followUpSend');
  if (input) input.disabled = busy;
  if (send) {
    send.disabled = busy;
    send.textContent = busy ? 'Mengirim…' : 'Kirim';
  }
}

function stopFollowUp() {
  if (!followUpController) return;
  followUpController.abort();
  followUpController = null;
  streamController = null;
  setFollowUpBusy(false);
  const stopBtn = document.getElementById('stopBtn');
  if (stopBtn) stopBtn.style.display = 'none';
  fullText += '\n\n> Dibatalkan.\n\n';
  renderMarkdown(fullText, false);
  showFooter();
  showFollowUpRow();
}

function sendFollowUp() {
  const input = document.getElementById('followUpInput');
  const question = input?.value.trim() || '';
  if (!question || followUpController || !lastActionData) return;

  input.value = '';
  followUpQuestion = question;
  turnAnswer = '';
  fullText += `\n\n---\n\n**Tanya:** ${question}\n\n`;
  renderMarkdown(fullText, true);
  setFollowUpBusy(true);

  const stopBtn = document.getElementById('stopBtn');
  if (stopBtn) stopBtn.style.display = 'inline-flex';

  const onChunk = (chunk) => {
    turnAnswer += chunk;
    fullText += chunk;
    scheduleRender();
  };

  const onDone = (event) => {
    followUpTurns.push({ question: followUpQuestion, answer: turnAnswer });
    lastDoneMeta = event || lastDoneMeta;
    lastUsage = event?.usage || lastUsage;
    followUpController = null;
    streamController = null;
    setFollowUpBusy(false);
    if (stopBtn) stopBtn.style.display = 'none';
    renderMarkdown(fullText, false);
    showFooter();
    showFollowUpRow();
  };

  const onError = (error) => {
    followUpController = null;
    streamController = null;
    setFollowUpBusy(false);
    if (stopBtn) stopBtn.style.display = 'none';
    fullText += `\n\n> Gagal: ${error.message}\n\n`;
    renderMarkdown(fullText, false);
    showFooter();
    showFollowUpRow();
  };

  if (lastActionData.screen) {
    followUpController = executeScreenFollowUpStream(
      lastActionData,
      initialAnswer,
      followUpTurns,
      question,
      lastDoneMeta?.provider || null,
      lastDoneMeta?.model || null,
      onChunk,
      onDone,
      onError
    );
  } else {
    followUpController = executeFollowUpStream(
      {
        action_id: lastActionData.action_id,
        content: lastActionData.content,
        image_base64: lastActionData.image_base64,
        image_mime_type: lastActionData.image_mime_type,
        target_lang: lastActionData.target_lang,
        user_prompt: lastActionData.user_prompt,
        provider: lastDoneMeta?.provider || null,
        model: lastDoneMeta?.model || null,
        initial_answer: initialAnswer,
        turns: followUpTurns,
        follow_up: question,
      },
      onChunk,
      onDone,
      onError
    );
  }
  streamController = followUpController;
}

// --- Rich Markdown Renderer ---

// Only http(s) and mailto may become clickable. Everything else is rendered as
// plain text, so `javascript:` (or file://, data:) cannot execute in the webview.
function sanitizeUrl(raw) {
  const value = String(raw || '').trim();
  if (!value) return null;
  const lowered = value.toLowerCase();
  if (lowered.startsWith('https://') || lowered.startsWith('http://') || lowered.startsWith('mailto:')) {
    return value;
  }
  return null;
}

function quoteAttr(value) {
  return String(value)
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

let renderQueued = false;
function scheduleRender() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    renderMarkdown(fullText, true);
  });
}

function renderMarkdown(text, isStreaming) {
  const resultContent = document.getElementById('resultContent');
  const stick = isNearBottom();

  let streamText = text;
  // If streaming and there is an unclosed code block, temporarily close it for live preview
  if (isStreaming) {
    const fences = (streamText.match(/```/g) || []).length;
    if (fences % 2 !== 0) {
      streamText += '\n```';
    }
  }

  // Escape HTML first, but preserve markdown structure
  let html = escapeHtml(streamText);

  // Phase 1: Extract and protect fenced code blocks
  const codeBlocks = [];
  html = html.replace(/```(\w*)\n([\s\S]*?)```/g, (match, lang, code) => {
    const placeholder = `%%CODEBLOCK_${codeBlocks.length}%%`;
    codeBlocks.push({ lang: lang.toLowerCase(), code: code.trimEnd() });
    return placeholder;
  });

  // Phase 2: Inline formatting (before block-level so we don't break blocks)

  // Headers — at line start
  html = html.replace(/^#### (.+)$/gm, '<h4>$1</h4>');
  html = html.replace(/^### (.+)$/gm, '<h3>$1</h3>');
  html = html.replace(/^## (.+)$/gm, '<h2>$1</h2>');
  html = html.replace(/^# (.+)$/gm, '<h1>$1</h1>');

  // Horizontal rules
  html = html.replace(/^(?:---|\*\*\*|___)\s*$/gm, '<hr>');

  // Blockquotes — lines starting with >
  html = html.replace(/^&gt; (.+)$/gm, '<blockquote><p>$1</p></blockquote>');
  // Merge adjacent blockquotes
  html = html.replace(/<\/blockquote>\n<blockquote>/g, '\n');

  // Task lists — must come before regular lists
  html = html.replace(/^- \[x\] (.+)$/gmi, '<li class="task-item checked"><input type="checkbox" checked disabled><span>$1</span></li>');
  html = html.replace(/^- \[ \] (.+)$/gmi, '<li class="task-item"><input type="checkbox" disabled><span>$1</span></li>');

  // Ordered lists
  html = html.replace(/^\d+\. (.+)$/gm, '<li class="ordered">$1</li>');

  // Unordered lists (after task lists to not double-match)
  html = html.replace(/^- (.+)$/gm, '<li>$1</li>');
  html = html.replace(/^\* (.+)$/gm, '<li>$1</li>');

  // Tables — detect | col | col | patterns
  html = html.replace(
    /((?:\|[^\n]+\|\s*\n)+)/g,
    (tableBlock) => {
      const rows = tableBlock.trim().split('\n').filter(r => r.includes('|'));
      if (rows.length < 2) return tableBlock;

      let tableHtml = '<table>';
      let headerDone = false;

      for (const row of rows) {
        const cells = row.split('|').map(c => c.trim()).filter(c => c !== '');
        if (cells.every(c => /^:?-{3,}:?$/.test(c))) {
          headerDone = true;
          continue;
        }

        const tag = headerDone ? 'td' : 'th';
        tableHtml += '<tr>' + cells.map(c => `<${tag}>${c}</${tag}>`).join('') + '</tr>';
        if (!headerDone) headerDone = true;
      }

      tableHtml += '</table>';
      return tableHtml;
    }
  );

  // Strikethrough
  html = html.replace(/~~([^~]+)~~/g, '<del>$1</del>');

  // Images first (otherwise the link rule would consume `![..](..)`).
  // CSP only permits local/data images, so remote markdown images become links
  // instead of broken image tags.
  html = html.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, (match, alt, url) => {
    const safe = sanitizeUrl(url);
    if (!safe || !/^https?:/i.test(safe)) return alt;
    return `<a href="#" data-href="${quoteAttr(safe)}" rel="noopener">🖼️ ${alt || 'Gambar'}</a>`;
  });

  // Links
  html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (match, label, url) => {
    const safe = sanitizeUrl(url);
    if (!safe) return label;
    return `<a href="#" data-href="${quoteAttr(safe)}" rel="noopener">${label}</a>`;
  });

  // Bold (double asterisk)
  html = html.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');

  // Italic (single asterisk)
  html = html.replace(/\*([^*]+)\*/g, '<em>$1</em>');

  // Inline code
  html = html.replace(/`([^`]+)`/g, '<code>$1</code>');

  // Phase 3: Wrap adjacent list items in proper UL/OL groups
  html = html.replace(
    /((?:<li(?! class="task).*<\/li>\s*)+)/g,
    (group) => {
      if (group.includes('class="ordered"')) {
        return '<ol>' + group.replace(/ class="ordered"/g, '') + '</ol>';
      }
      return '<ul>' + group + '</ul>';
    }
  );

  // Group task list items
  html = html.replace(
    /((?:<li class="task-item.*<\/li>\s*)+)/g,
    '<ul class="task-list">$1</ul>'
  );

  // Phase 4: Restore code blocks with syntax highlighting and copy buttons
  codeBlocks.forEach((block, i) => {
    const placeholder = `%%CODEBLOCK_${i}%%`;
    const langClass = block.lang ? ` lang-${block.lang}` : '';
    const langAttr = block.lang ? ` data-lang="${block.lang}"` : '';
    const highlightedCode = highlightCode(block.code, block.lang);
    html = html.replace(
      placeholder,
      `<div class="code-block-wrap">
        <div class="code-block-header">
          <span class="code-block-lang">${block.lang || 'code'}</span>
          <button class="btn-copy-code" data-code-idx="${i}" title="Salin kode">Salin</button>
        </div>
        <pre${langAttr}><code class="${langClass}">${highlightedCode}</code></pre>
      </div>`
    );
  });

  // Phase 5: Paragraph wrapping
  let parts = html.split(/\n\n+/);
  html = parts.map(part => {
    part = part.trim();
    if (!part) return '';
    if (/^<(h[1-6]|ul|ol|table|blockquote|hr|pre|div|p)\b/.test(part)) {
      return part;
    }
    part = part.replace(/\n/g, '<br>');
    return `<p>${part}</p>`;
  }).join('');

  // Add typing cursor if still streaming (at end)
  if (isStreaming && fullText.trim()) {
    html += '<span class="typing-cursor"></span>';
  }

  resultContent.innerHTML = html;

  // Attach copy listeners for code blocks
  resultContent.querySelectorAll('.btn-copy-code').forEach(btn => {
    btn.addEventListener('click', (e) => {
      e.stopPropagation();
      const idx = parseInt(btn.dataset.codeIdx);
      const code = codeBlocks[idx]?.code;
      if (code) {
        window.shortcutAI.copyToClipboard(code);
        btn.textContent = 'Tersalin!';
        btn.classList.add('copied');
        setTimeout(() => {
          btn.textContent = 'Salin';
          btn.classList.remove('copied');
        }, 1800);
      }
    });
  });

  if (stick) {
    resultContent.scrollTop = resultContent.scrollHeight;
    hideNewContent();
  } else {
    showNewContent();
  }
}

// --- Syntax Highlighting ---
const KEYWORDS = {
  js: ['const','let','var','function','return','if','else','for','while','class','import','export','from','async','await','try','catch','throw','new','this','typeof','instanceof','undefined','null','true','false','switch','case','break','continue','default','of','in','yield'],
  py: ['def','return','if','elif','else','for','while','class','import','from','as','try','except','finally','raise','with','yield','lambda','pass','break','continue','and','or','not','in','is','None','True','False','async','await','global','nonlocal'],
  ts: ['const','let','var','function','return','if','else','for','while','class','import','export','from','async','await','try','catch','throw','new','this','typeof','interface','type','enum','extends','implements','undefined','null','true','false'],
  rust: ['fn','let','mut','pub','use','mod','struct','enum','impl','trait','match','if','else','for','while','loop','return','async','await','move','ref','self','Self','crate','super','where','dyn','const','static','type','unsafe','extern','true','false','Some','None','Ok','Err','String','Vec','Option','Result'],
  go: ['package','import','func','var','const','type','struct','interface','map','chan','go','defer','select','case','default','if','else','for','range','return','break','continue','switch','nil','true','false'],
  java: ['public','private','protected','class','interface','enum','extends','implements','static','final','void','int','long','double','float','boolean','char','String','new','return','if','else','for','while','switch','case','break','continue','try','catch','finally','throw','throws','import','package','null','true','false'],
  c: ['int','char','float','double','void','long','short','unsigned','signed','struct','union','enum','typedef','static','const','return','if','else','for','while','do','switch','case','break','continue','sizeof','include','define','NULL'],
  cpp: ['int','char','float','double','void','long','short','unsigned','signed','struct','class','template','typename','namespace','using','public','private','protected','virtual','override','const','constexpr','auto','return','if','else','for','while','do','switch','case','break','continue','new','delete','nullptr','true','false','std'],
  sh: ['if','then','else','elif','fi','for','do','done','while','case','esac','function','export','local','echo','cd','sudo','npm','git','docker','curl'],
  json: ['true','false','null'],
  yaml: ['true','false','null'],
  html: ['div','span','p','a','button','input','form','body','head','html','script','style','meta','link','img','h1','h2','h3','h4','h5','h6','ul','ol','li','table','tr','td','th','section','header','footer','nav','main','article','aside'],
  css: ['color','background','border','margin','padding','display','position','width','height','font-size','font-weight','flex','grid','align','justify','text','overflow'],
  sql: ['SELECT','FROM','WHERE','INSERT','INTO','VALUES','UPDATE','SET','DELETE','CREATE','TABLE','ALTER','DROP','INDEX','JOIN','LEFT','RIGHT','INNER','OUTER','ON','AND','OR','NOT','NULL','AS','ORDER','BY','GROUP','HAVING','LIMIT','OFFSET'],
};
const ALIASES = { javascript: 'js', typescript: 'ts', python: 'py', rs: 'rust', golang: 'go', bash: 'sh', shell: 'sh', console: 'sh', yml: 'yaml', jsonc: 'json' };

function commentPattern(key) {
  switch (key) {
    case 'py':
    case 'sh':
    case 'yaml':
      return '(?:^|\\s)#.*$';
    case 'sql':
      return '--.*$';
    case 'js':
    case 'ts':
    case 'rust':
    case 'go':
    case 'java':
    case 'c':
    case 'cpp':
    case 'css':
      return '(?:\\/\\/.*$|\\/\\*[\\s\\S]*?\\*\\/)';
    default:
      return null;
  }
}

function highlightCode(code, lang) {
  const key = ALIASES[lang] || lang;
  const keywords = KEYWORDS[key];

  // Unknown language or HTML: never re-tokenise markup we cannot parse safely.
  if (!keywords || !key || key === 'html') return escapeHtml(code);

  // One pass, so inserted spans can never be re-matched by a later rule.
  const comment = commentPattern(key) || '(?!)';
  const pattern = new RegExp(
    `(${comment})|("(?:[^"\\\\]|\\\\.)*"|'(?:[^'\\\\]|\\\\.)*'|\`(?:[^\`\\\\]|\\\\.)*\`)|(\\b\\d+\\.?\\d*\\b)|\\b(${keywords.join('|')})\\b`,
    'gm'
  );

  return escapeHtml(code).replace(pattern, (match, isComment, isString, isNumber, isKeyword) => {
    if (isComment) return `<span class="token comment">${match}</span>`;
    if (isString) return `<span class="token string">${match}</span>`;
    if (isNumber) return `<span class="token number">${match}</span>`;
    if (isKeyword) return `<span class="token keyword">${match}</span>`;
    return match;
  });
}

// --- Show Footer ---
function showFooter() {
  const resultFooter = document.getElementById('resultFooter');
  const resultStats = document.getElementById('resultStats');

  const elapsed = ((Date.now() - startTime) / 1000).toFixed(1);
  const wordCount = fullText.split(/\s+/).filter(Boolean).length;
  let extra = '';
  if (lastUsage) {
    const total = (lastUsage.prompt_tokens || 0) + (lastUsage.completion_tokens || 0);
    if (total > 0) {
      const tokenText = total >= 1000 ? `${(total / 1000).toFixed(1)}k token` : `${total} token`;
      extra += ` · ${tokenText}`;
    }
    if (typeof lastUsage.cost === 'number') {
      const cost = lastUsage.cost < 0.0001 && lastUsage.cost > 0
        ? '<$0.0001'
        : `$${lastUsage.cost.toFixed(4)}`;
      extra += ` · ${cost}`;
    }
  }
  resultStats.innerHTML = `${wordCount} kata · ${elapsed}s${extra}`;

  const stopBtn = document.getElementById('stopBtn');
  if (stopBtn) stopBtn.style.display = 'none';
  const copyBtn = document.getElementById('copyBtn');
  const exportBtn = document.getElementById('exportBtn');
  if (copyBtn) copyBtn.style.display = 'inline-flex';
  if (exportBtn) exportBtn.style.display = 'inline-flex';

  resultFooter.style.display = 'flex';
  resultFooter.classList.add('animate-slide-up');
}

// --- Copy Result ---
function copyResult() {
  if (!fullText) return;

  window.shortcutAI.copyToClipboard(fullText);

  const copyBtn = document.getElementById('copyBtn');
  copyBtn.innerHTML = 'Tersalin!';
  copyBtn.classList.add('copied');

  setTimeout(() => {
    copyBtn.innerHTML = 'Salin';
    copyBtn.classList.remove('copied');
  }, 2000);
}

// --- Export Result ---
async function exportResult() {
  if (!fullText) return;

  try {
    const result = await window.shortcutAI.saveFileDialog({
      defaultName: 'shortcut-ai-result.md',
      content: fullText,
    });

    if (result.success) {
      const exportBtn = document.getElementById('exportBtn');
      exportBtn.innerHTML = 'Tersimpan!';
      setTimeout(() => {
        exportBtn.innerHTML = 'Ekspor';
      }, 2000);
    }
  } catch (err) {
    console.error('Export failed:', err);
    showError('Gagal menyimpan file: ' + err.message);
  }
}

// --- Show Error ---
function showError(message) {
  hideNewContent();
  hideFollowUpRow();
  setFollowUpBusy(false);
  const resultContent = document.getElementById('resultContent');
  const hasRetry = !!lastActionData;

  resultContent.innerHTML = `
    <div class="result-error animate-scale-in">
      <div class="result-error-icon">⚠️</div>
      <div class="result-error-msg">Terjadi Kesalahan</div>
      <div class="result-error-detail">${escapeHtml(message)}</div>
      <div style="display:flex;gap:8px;justify-content:center;margin-top:12px;flex-wrap:wrap;">
        ${hasRetry ? '<button class="btn btn-primary" id="retryBtn">Coba lagi</button>' : ''}
        <button class="btn btn-ghost" id="errOpenSettings">Buka Pengaturan</button>
        <button class="btn btn-ghost" id="errClose">Tutup</button>
      </div>
    </div>
  `;
  document.getElementById('errOpenSettings')?.addEventListener('click', () => window.shortcutAI.openSettings('providers'));
  document.getElementById('errClose')?.addEventListener('click', () => window.shortcutAI.closeWindow());
  document.getElementById('retryBtn')?.addEventListener('click', () => {
    if (lastActionData) startStreaming(lastActionData);
  });
  // also hide footer actions while in error
  const footer = document.getElementById('resultFooter');
  if (footer) footer.style.display = 'none';
}

function escapeHtml(text) {
  const div = document.createElement('div');
  div.textContent = text;
  return div.innerHTML;
}

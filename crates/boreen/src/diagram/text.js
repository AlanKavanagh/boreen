"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

C4.truncateMiddle = function (text, max) {
  const s = String(text === undefined || text === null ? "" : text);
  const limit = Math.max(0, Math.floor(Number(max) || 0));
  if (limit === 0) return "";
  if (s.length <= limit) return s;
  if (limit === 1) return "…";
  const remain = limit - 1;
  const left = Math.ceil(remain / 2);
  const right = Math.floor(remain / 2);
  return s.slice(0, left) + "…" + (right > 0 ? s.slice(s.length - right) : "");
};

C4.fitLabel = function (text, width, options) {
  const opts = options || {};
  const fontSize = Number(opts.fontSize) || 11;
  const factor = opts.factor === undefined ? 0.6 : Number(opts.factor);
  const padding = opts.padding === undefined ? 0 : Number(opts.padding);
  const charWidth = fontSize * factor;
  const usable = Number(width) - padding;
  const maxChars = charWidth > 0 && usable > 0
    ? Math.max(1, Math.floor(usable / charWidth + 1e-9))
    : 1;
  const s = String(text === undefined || text === null ? "" : text);
  if (s.length <= maxChars) return s;
  const sepIndex = s.lastIndexOf("::");
  const dotIndex = s.lastIndexOf(" · ");
  const splitIndex = dotIndex > sepIndex ? dotIndex : sepIndex;
  if (splitIndex > 0) {
    const suffix = s.slice(splitIndex);
    if (suffix.length <= Math.floor(maxChars * 0.6)) {
      const headBudget = maxChars - suffix.length;
      const head = s.slice(0, splitIndex);
      if (headBudget > 0) {
        return C4.truncateMiddle(head, headBudget) + suffix;
      }
    }
  }
  return C4.truncateMiddle(s, maxChars);
};

const OPERATOR_WORDS = {
  "operator<": "Less than",
  "operator<<": "Left shift",
  "operator<=": "Less or equal",
  "operator>": "Greater than",
  "operator>>": "Right shift",
  "operator>=": "Greater or equal",
  "operator==": "Equal",
  "operator!=": "Not equal",
  "operator+": "Plus",
  "operator-": "Minus",
  "operator*": "Multiply",
  "operator/": "Divide",
  "operator%": "Modulo",
  "operator[]": "Index",
  "operator()": "Call",
  "operator->": "Member access",
  "operator=": "Assign",
  "operator&": "Bitwise and",
  "operator|": "Bitwise or",
  "operator^": "Bitwise xor",
  "operator!": "Logical not",
  "operator~": "Bitwise not",
  "operator,": "Comma"
};

function stripVisibility(text) {
  return String(text || "")
    .replace(/^(pub\s*\([^)]*\)|pub|public|private|protected|internal)\s+/, "")
    .trim();
}

function operatorPhrase(text) {
  const compact = String(text || "").replace(/\s+/g, "");
  if (OPERATOR_WORDS[compact]) return OPERATOR_WORDS[compact];
  const tail = compact.replace(/^operator/, "");
  return tail ? "Operator " + tail : "Operator";
}

function stripBalancedGenerics(text) {
  const s = String(text || "");
  if (/\boperator\b/.test(s)) return s;
  let out = "";
  let depth = 0;
  for (const ch of s) {
    if (ch === "<") {
      depth++;
    } else if (ch === ">" && depth > 0) {
      depth--;
    } else if (depth === 0) {
      out += ch;
    }
  }
  return out;
}

function splitWords(text) {
  return String(text || "")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/[_\-./$]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function readableWords(text) {
  const words = splitWords(text).split(" ").filter(Boolean);
  const out = [];
  for (let i = 0; i < words.length; i++) {
    const word = words[i];
    let rendered;
    if (/^[A-Z0-9]{2,}$/.test(word)) {
      rendered = word;
    } else {
      rendered = word.toLowerCase();
    }
    if (i === 0 && !/^[A-Z0-9]{2,}$/.test(word)) {
      rendered = rendered.charAt(0).toUpperCase() + rendered.slice(1);
    }
    out.push(rendered);
  }
  return out.join(" ");
}

function rawSource(node) {
  return String((node && (node.qualified_name || node.label || node.id)) || "");
}

function ownerFromSegment(segment) {
  let s = String(segment || "").trim();
  const asMatch = s.match(/^<(.+?)\s+as\s+.+>$/);
  if (asMatch) s = asMatch[1];
  s = stripVisibility(s).replace(/^&+\s*/, "").replace(/^mut\s+/, "");
  s = stripBalancedGenerics(s);
  const parts = s.split(/::|[.:]/).filter(Boolean);
  s = parts.length ? parts[parts.length - 1] : s;
  s = s.replace(/^_+/, "").replace(/_+$/, "");
  return s.trim();
}

C4.readerLabelParts = function (node) {
  if (!node) return { label: "", owner: "", file: "", line: null, id: "" };
  if (node.kind === "residual" || node.change === "context" && !node.qualified_name && !node.label) {
    return {
      label: node.label || node.id || "",
      owner: "",
      file: node.file || "",
      line: node.line || null,
      id: node.id || ""
    };
  }
  const raw = rawSource(node);
  const fallback = raw || String(node.id || "");
  if (!raw) return { label: fallback, owner: "", file: "", line: null, id: node.id || "" };

  let closure = false;
  let segments = raw.split("::").map(function (segment) {
    return segment.trim();
  }).filter(Boolean);
  if (segments.length > 1 && segments[0].indexOf(":") >= 0) segments = segments.slice(1);
  segments = segments.map(function (segment) {
    let s = segment;
    if (/\{\{closure\}\}|\$closure\$/.test(s)) closure = true;
    s = s.replace(/\{\{closure\}\}/g, "").replace(/\$closure\$[^$]*\$?/g, "");
    if (/^h[0-9a-f]{6,}$/i.test(s)) return "";
    return s;
  }).filter(Boolean);
  if (!segments.length) {
    return { label: fallback, owner: "", file: node.file || "", line: node.line || null, id: node.id || "" };
  }

  const leafSegment = segments[segments.length - 1];
  let leafText = leafSegment;
  if (/operator/.test(leafText)) {
    leafText = operatorPhrase(leafText);
  } else {
    leafText = stripVisibility(leafText).replace(/^&+\s*/, "").replace(/^mut\s+/, "");
    leafText = stripBalancedGenerics(leafText).replace(/\(\)\s*$/, "");
    leafText = leafText.replace(/^_+/, "").replace(/_+$/, "");
    leafText = leafText.replace(/_{2,}/g, " ");
    leafText = readableWords(leafText);
  }
  if (closure) leafText = (leafText ? leafText + " " : "") + "closure";
  if (!leafText) {
    return { label: fallback, owner: "", file: node.file || "", line: node.line || null, id: node.id || "" };
  }
  const ownerSegment = segments.length > 1 ? segments[segments.length - 2] : "";
  return {
    label: leafText,
    owner: ownerFromSegment(ownerSegment),
    file: node.file || "",
    line: node.line || null,
    id: node.id || ""
  };
};

C4.readerLabel = function (node) {
  return C4.readerLabelParts(node).label;
};

function sourceStem(file) {
  return String(file || "").split("/").pop() || "";
}

function collisionQualifier(part, tier) {
  if (tier === 0) return part.owner || "";
  if (tier === 1) return sourceStem(part.file);
  if (tier === 2) {
    const stem = sourceStem(part.file);
    if (!stem) return "";
    return stem + (part.line ? ":" + part.line : "");
  }
  return part.id || "";
}

C4.readerLabels = function (nodes, layer) {
  const list = nodes || [];
  const map = new Map();
  if (layer && layer !== "symbol") {
    for (const node of list) {
      if (!node) continue;
      if (node.kind === "residual") map.set(node.id, node.label || node.id);
      else map.set(node.id, node.label || node.qualified_name || node.id);
    }
    return map;
  }
  const groups = new Map();
  for (const node of list) {
    if (!node || !node.id) continue;
    if (node.kind === "residual") {
      map.set(node.id, node.label || node.id);
      continue;
    }
    const part = C4.readerLabelParts(node);
    let bucket = groups.get(part.label);
    if (!bucket) {
      bucket = [];
      groups.set(part.label, bucket);
    }
    bucket.push(part);
  }
  for (const [base, bucket] of groups.entries()) {
    if (bucket.length === 1) {
      map.set(bucket[0].id, base);
      continue;
    }
    let unresolved = bucket.slice();
    for (let tier = 0; tier < 4 && unresolved.length; tier++) {
      const buckets = new Map();
      for (const part of unresolved) {
        const q = collisionQualifier(part, tier);
        if (!q) continue;
        const candidate = base + " · " + q;
        let ids = buckets.get(candidate);
        if (!ids) {
          ids = [];
          buckets.set(candidate, ids);
        }
        ids.push(part);
      }
      const remaining = [];
      for (const [candidate, parts] of buckets.entries()) {
        if (parts.length === 1) {
          map.set(parts[0].id, candidate);
        } else {
          for (const part of parts) remaining.push(part);
        }
      }
      for (const part of unresolved) {
        if (!bucketsHasPart(buckets, part)) remaining.push(part);
      }
      unresolved = remaining;
    }
    for (const part of unresolved) {
      map.set(part.id, base + " · " + (part.id || part.file || ""));
    }
  }
  return map;
};

function bucketsHasPart(buckets, target) {
  for (const parts of buckets.values()) {
    if (parts.indexOf(target) >= 0) return true;
  }
  return false;
}

C4.nodePrimaryText = function (node, labels, glyph) {
  if (!node) return "";
  if (node.kind === "residual") return node.label || "";
  let base = null;
  if (labels) {
    base = typeof labels.get === "function" ? labels.get(node.id) : labels[node.id];
  }
  if (!base) base = C4.readerLabel(node);
  return glyph ? glyph + " " + base : base;
};

C4.placeCard = function (paneW, paneH, anchor, cardW, cardH, margin) {
  const m = margin === undefined ? 8 : Math.max(0, Number(margin) || 0);
  const pw = Math.max(0, Number(paneW) || 0);
  const ph = Math.max(0, Number(paneH) || 0);
  const cw = Math.max(0, Number(cardW) || 0);
  const ch = Math.max(0, Number(cardH) || 0);
  const ax = Number(anchor && anchor.x) || 0;
  const ay = Number(anchor && anchor.y) || 0;
  const aw = anchor && anchor.w !== undefined ? Math.max(0, Number(anchor.w) || 0) : 0;
  const ah = anchor && anchor.h !== undefined ? Math.max(0, Number(anchor.h) || 0) : 0;
  const gap = 8;
  let x = ax + aw + gap;
  let y = ay + ah + gap;
  if (x + cw > pw - m) x = ax - cw - gap;
  if (y + ch > ph - m) y = ay - ch - gap;
  const maxX = Math.max(m, pw - m - cw);
  const maxY = Math.max(m, ph - m - ch);
  return {
    x: Math.max(m, Math.min(x, maxX)),
    y: Math.max(m, Math.min(y, maxY))
  };
};

C4.sourceLocation = function (node) {
  if (!node || !node.file) return "";
  return node.file + (node.line ? ":" + node.line : "");
};

C4.nodeSubline = function (node, layer) {
  if (!node) return "";
  if (node.kind === "residual") return node.sublabel || "";
  if (layer === "symbol" && node.stdlib) {
    const count = (node.stdlib.members || []).length;
    return count + (count === 1 ? " std symbol" : " std symbols");
  }
  const desc = node.descendants || [];
  if (layer === "symbol" || (!desc.length && node.file)) {
    return C4.sourceLocation(node);
  }
  let added = 0, removed = 0, changed = 0;
  for (const d of desc) {
    if (d.change === "added") added++;
    else if (d.change === "removed") removed++;
    else if (d.change === "changed") changed++;
  }
  if (added || removed || changed) return "+" + added + " -" + removed + " ~" + changed + " symbols";
  return "";
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;

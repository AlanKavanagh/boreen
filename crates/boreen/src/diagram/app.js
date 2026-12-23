const SVG_NS = "http://www.w3.org/2000/svg";
const model = JSON.parse(document.getElementById("boreen-profile-diff").textContent || "{}");
const applicable = Array.isArray(model.applicable_layers) ? model.applicable_layers.slice() : [];
const defaults = model.defaults || {};
const summary = model.summary || {};
const BREAKPOINT_PX = 1100;
const narrowViewport = window.matchMedia("(max-width: " + (BREAKPOINT_PX - 1) + "px)").matches;
const initialFilters = V.defaultFilterState(defaults, applicable[0] || "symbol");
const state = {
  layer: applicable[0] || "symbol",
  focus: "",
  fileFilter: [],
  selected: null,
  selectedEdge: null,
  view: { x: 0, y: 0, k: 1 },
  zoomTo: null,
  dragging: null,
  lastLayoutKey: null,
  hideTests: initialFilters.hideTests,
  materialOnly: initialFilters.materialOnly,
  materialityPct: initialFilters.materialityPct,
  topN: initialFilters.topN,
  minEdgeWeight: initialFilters.minEdgeWeight,
  coverageOnly: initialFilters.coverageOnly,
  nodeKinds: Object.assign({}, initialFilters.nodeKinds),
  edgeKinds: Object.assign({}, initialFilters.edgeKinds),
  filesCollapsed: false,
  briefCollapsed: false,
  triageCollapsed: false,
  reviewCollapsed: narrowViewport,
  detailsCollapsed: narrowViewport,
  promotedNodes: new Set(),
  promotedEdges: new Set()
};
let layout = { boxes: {}, width: 720, height: 360 };

function clearPromotions() {
  state.promotedNodes = new Set();
  state.promotedEdges = new Set();
}

function nextApplicableLayer() {
  const idx = applicable.indexOf(state.layer);
  if (idx < 0 || idx >= applicable.length - 1) return null;
  return applicable[idx + 1];
}

function drillDown(id) {
  const next = nextApplicableLayer();
  if (!next) return;
  clearPromotions();
  state.focus = id;
  state.fileFilter = [];
  state.layer = next;
  state.selected = null;
  state.selectedEdge = null;
  state.topN = next === "symbol" ? 40 : 0;
  state.minEdgeWeight = 0;
  state.view = { x: 0, y: 0, k: 1 };
  syncControls();
  render();
}

function clientToSvg(ev) {
  const svg = document.getElementById("graph");
  if (svg.createSVGPoint && svg.getScreenCTM) {
    const ctm = svg.getScreenCTM();
    if (ctm) {
      const pt = svg.createSVGPoint();
      pt.x = ev.clientX;
      pt.y = ev.clientY;
      const p = pt.matrixTransform(ctm.inverse());
      return { x: p.x, y: p.y };
    }
  }
  const rect = svg.getBoundingClientRect();
  return V.mapPointer(rect, ev.clientX, ev.clientY);
}

function zoomAt(factor, cx, cy) {
  state.view = V.zoomAt(state.view, factor, cx, cy);
  applyViewTransform();
}

function render() {
  clearHiddenSelection();
  populateFindOptions();
  renderToolbar();
  renderFiles();
  renderBrief();
  renderTriage();
  renderDetails();
  syncDetailsToggle();
  renderGraph();
}

document.getElementById("chk-hide-tests").addEventListener("change", function (ev) {
  state.hideTests = !!ev.target.checked;
  render();
});
document.getElementById("chk-material").addEventListener("change", function (ev) {
  state.materialOnly = !!ev.target.checked;
  syncControls();
  render();
});
const chkUncovered = document.getElementById("chk-uncovered");
if (chkUncovered) {
  chkUncovered.addEventListener("change", function (ev) {
    state.coverageOnly = !!ev.target.checked;
    render();
  });
}
document.getElementById("min-share").addEventListener("change", function (ev) {
  const v = parseFloat(ev.target.value);
  state.materialityPct = (isFinite(v) && v >= 0) ? v : 0;
  syncControls();
  render();
});
document.getElementById("top-n").addEventListener("change", function (ev) {
  state.topN = parseInt(ev.target.value, 10) || 0;
  render();
});
document.getElementById("min-edge").addEventListener("change", function (ev) {
  const v = parseInt(ev.target.value, 10);
  state.minEdgeWeight = (isFinite(v) && v > 0) ? v : 0;
  syncControls();
  render();
});
[
  ["chk-node-added", "nodeKinds", "added"],
  ["chk-node-changed", "nodeKinds", "changed"],
  ["chk-node-removed", "nodeKinds", "removed"],
  ["chk-edge-added", "edgeKinds", "added"],
  ["chk-edge-removed", "edgeKinds", "removed"]
].forEach(function (item) {
  const input = document.getElementById(item[0]);
  if (!input) return;
  input.addEventListener("change", function (ev) {
    state[item[1]][item[2]] = !!ev.target.checked;
    syncControls();
    render();
  });
});

const btnResetFilters = document.getElementById("btn-reset-filters");
if (btnResetFilters) {
  btnResetFilters.addEventListener("click", resetFilters);
}
const btnToggleBrief = document.getElementById("btn-toggle-brief");
if (btnToggleBrief) {
  btnToggleBrief.addEventListener("click", function () {
    state.briefCollapsed = !state.briefCollapsed;
    syncPanelToggles();
    renderGraph();
  });
}
const btnToggleFiles = document.getElementById("btn-toggle-files");
if (btnToggleFiles) {
  btnToggleFiles.addEventListener("click", function () {
    state.filesCollapsed = !state.filesCollapsed;
    syncPanelToggles();
    renderGraph();
  });
}
const btnToggleTriage = document.getElementById("btn-toggle-triage");
if (btnToggleTriage) {
  btnToggleTriage.addEventListener("click", function () {
    state.triageCollapsed = !state.triageCollapsed;
    syncPanelToggles();
    renderGraph();
  });
}

document.getElementById("btn-zoom-in").addEventListener("click", function () {
  const pane = paneSize();
  zoomAt(1.2, pane.w / 2, pane.h / 2);
});
document.getElementById("btn-zoom-out").addEventListener("click", function () {
  const pane = paneSize();
  zoomAt(1 / 1.2, pane.w / 2, pane.h / 2);
});
const btnFit = document.getElementById("btn-fit");
if (btnFit) {
  btnFit.addEventListener("click", function () {
    const pane = paneSize();
    state.view = V.fitView(pane.w, pane.h, layout.width, layout.height, 24);
    applyViewTransform();
  });
}
document.getElementById("btn-reset").addEventListener("click", function () {
  state.view = { x: 0, y: 0, k: 1 };
  render();
});
document.getElementById("btn-toggle-details").addEventListener("click", function () {
  state.detailsCollapsed = !state.detailsCollapsed;
  syncDetailsToggle();
  renderGraph();
});
document.getElementById("btn-toggle-review").addEventListener("click", function () {
  state.reviewCollapsed = !state.reviewCollapsed;
  syncPanelToggles();
  renderGraph();
});
const findInput = document.getElementById("find-input");
findInput.addEventListener("change", function (ev) { jumpToFind(ev.target.value); });
findInput.addEventListener("keydown", function (ev) {
  if (ev.key === "Enter") {
    ev.preventDefault();
    jumpToFind(ev.target.value);
  }
});

const svg = document.getElementById("graph");
svg.addEventListener("wheel", function (ev) {
  ev.preventDefault();
  const p = clientToSvg(ev);
  zoomAt(ev.deltaY < 0 ? 1.1 : 1 / 1.1, p.x, p.y);
}, { passive: false });

svg.addEventListener("pointerdown", function (ev) {
  if (ev.target && ev.target.closest && ev.target.closest(".node, .edge")) return;
  const p = clientToSvg(ev);
  state.dragging = { ux: p.x, uy: p.y, vx: state.view.x, vy: state.view.y };
  svg.classList.add("dragging");
  if (svg.setPointerCapture) svg.setPointerCapture(ev.pointerId);
});
svg.addEventListener("pointermove", function (ev) {
  if (!state.dragging) return;
  const p = clientToSvg(ev);
  state.view.x = state.dragging.vx + (p.x - state.dragging.ux);
  state.view.y = state.dragging.vy + (p.y - state.dragging.uy);
  applyViewTransform();
});
function endDrag() {
  state.dragging = null;
  svg.classList.remove("dragging");
}
svg.addEventListener("pointerup", endDrag);
svg.addEventListener("pointercancel", endDrag);
svg.addEventListener("click", function (ev) {
  if (ev.target && ev.target.closest && ev.target.closest(".node, .edge")) return;
  if (state.selected || state.selectedEdge) {
    clearSelection();
    render();
  }
});
svg.addEventListener("keydown", function (ev) {
  if (ev.target !== svg) return;
  const pane = paneSize();
  const step = 48;
  if (ev.key === "ArrowLeft") {
    state.view.x += step; applyViewTransform(); ev.preventDefault();
  } else if (ev.key === "ArrowRight") {
    state.view.x -= step; applyViewTransform(); ev.preventDefault();
  } else if (ev.key === "ArrowUp") {
    state.view.y += step; applyViewTransform(); ev.preventDefault();
  } else if (ev.key === "ArrowDown") {
    state.view.y -= step; applyViewTransform(); ev.preventDefault();
  } else if (ev.key === "+" || ev.key === "=") {
    zoomAt(1.2, pane.w / 2, pane.h / 2); ev.preventDefault();
  } else if (ev.key === "-" || ev.key === "_") {
    zoomAt(1 / 1.2, pane.w / 2, pane.h / 2); ev.preventDefault();
  } else if (ev.key === "f" || ev.key === "F" || ev.key === "0") {
    state.view = V.fitView(pane.w, pane.h, layout.width, layout.height, 24);
    applyViewTransform(); ev.preventDefault();
  } else if (ev.key === "Escape") {
    ev.preventDefault();
    if (hideIdentityCard()) return;
    if (state.selected || state.selectedEdge) {
      clearSelection(); render();
    } else if (state.focus) {
      state.focus = ""; state.lastLayoutKey = null; clearPromotions(); render();
    } else if (state.fileFilter && state.fileFilter.length) {
      state.fileFilter = []; state.lastLayoutKey = null; clearPromotions(); render();
    }
  }
});
window.addEventListener("keydown", function (ev) {
  if (ev.key !== "Escape") return;
  const tag = ev.target && ev.target.tagName ? ev.target.tagName.toLowerCase() : "";
  if (tag === "input" || tag === "select" || tag === "textarea") return;
  if (hideIdentityCard()) return;
  if (state.selected || state.selectedEdge) {
    clearSelection();
    render();
  }
});

window.addEventListener("resize", function () { renderGraph(); });
const graphWrap = document.getElementById("graph-wrap");
if (graphWrap && typeof ResizeObserver !== "undefined") {
  const ro = new ResizeObserver(function () { renderGraph(); });
  ro.observe(graphWrap);
}

syncControls();
render();

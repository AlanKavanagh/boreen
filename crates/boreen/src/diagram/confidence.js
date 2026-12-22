"use strict";
const C4 = (globalThis.C4View = globalThis.C4View || {});

const Z_95 = 1.959963984540054;

function wilsonInterval(weight, total) {
  const n = Number(total);
  const x = Number(weight);
  const p = x / n;
  const z2 = Z_95 * Z_95;
  const denom = 1 + z2 / n;
  const center = (p + z2 / (2 * n)) / denom;
  const margin = Z_95 * Math.sqrt((p * (1 - p)) / n + z2 / (4 * n * n)) / denom;
  return { low: center - margin, high: center + margin, p: p };
}

C4.shareDeltaInterval = function (baseWeight, targetWeight, baseTotal, targetTotal) {
  const bTotal = Number(baseTotal);
  const tTotal = Number(targetTotal);
  if (!Number.isFinite(bTotal) || !Number.isFinite(tTotal) || bTotal <= 0 || tTotal <= 0) {
    return { available: false, reason: "missing_totals" };
  }
  const bWeight = Number(baseWeight);
  const tWeight = Number(targetWeight);
  if (!Number.isFinite(bWeight) || !Number.isFinite(tWeight) ||
      bWeight < 0 || tWeight < 0 || bWeight > bTotal || tWeight > tTotal) {
    return { available: false, reason: "out_of_range" };
  }
  const base = wilsonInterval(bWeight, bTotal);
  const target = wilsonInterval(tWeight, tTotal);
  const delta = target.p - base.p;
  const lower = delta - Math.sqrt(
    Math.pow(target.p - target.low, 2) + Math.pow(base.high - base.p, 2)
  );
  const upper = delta + Math.sqrt(
    Math.pow(target.high - target.p, 2) + Math.pow(base.p - base.low, 2)
  );
  const deltaPp = delta * 100;
  const lowPp = lower * 100;
  const highPp = upper * 100;
  return {
    available: true,
    reason: null,
    deltaPp: deltaPp,
    lowPp: lowPp,
    highPp: highPp,
    spansZero: lowPp <= 0 && highPp >= 0
  };
};

C4.samplingApplicability = function (kind, layer, model, item) {
  const inputs = (model && model.inputs) || {};
  if (layer !== "symbol" || !C4.countWeightsAvailable(inputs)) {
    return { applicable: false, reason: "not_applicable", text: "sampling interval not applicable", interval: null };
  }
  if (!item) {
    return { applicable: false, reason: "not_applicable", text: "sampling interval not applicable", interval: null };
  }
  if (kind === "node") {
    if (item.kind === "residual" || item.is_context || item.change === "context") {
      return { applicable: false, reason: "not_applicable", text: "sampling interval not applicable", interval: null };
    }
  } else if (item.change === "context") {
    return { applicable: false, reason: "not_applicable", text: "sampling interval not applicable", interval: null };
  }
  const summary = (model && model.summary) || {};
  const interval = C4.shareDeltaInterval(
    item.weight_base,
    item.weight_target,
    summary.base_samples,
    summary.target_samples
  );
  if (!interval.available) {
    return {
      applicable: false,
      reason: interval.reason,
      text: "sampling interval unavailable",
      interval: interval
    };
  }
  return { applicable: true, reason: null, text: null, interval: interval };
};

C4.intervalText = function (interval) {
  if (!interval || !interval.available) {
    const reason = interval && interval.reason;
    return reason === "missing_totals" || reason === "out_of_range"
      ? "sampling interval unavailable"
      : "sampling interval not applicable";
  }
  let text = C4.signedPp(interval.deltaPp) + " pp (95% approx. " +
    C4.signedPp(interval.lowPp) + " to " + C4.signedPp(interval.highPp) + ")";
  if (interval.spansZero) text += " · within sampling noise";
  return text;
};

C4.samplingText = function (kind, layer, model, item) {
  const status = C4.samplingApplicability(kind, layer, model, item);
  if (!status.applicable) return status.text;
  return C4.intervalText(status.interval);
};

if (typeof module !== "undefined" && module.exports) module.exports = C4;

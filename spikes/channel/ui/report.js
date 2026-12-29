// Strandis Wave 0 spike: report shaping helpers (no bundler; attaches to window).
//
// Percentiles use linear interpolation over the sorted samples:
//   position = (n - 1) * q / 100, interpolating between the neighbouring ranks.
// This matches `percentile` in src-tauri/src/report.rs.

(function () {
  'use strict';

  function round3(value) {
    return Math.round(value * 1000) / 1000;
  }

  function round6(value) {
    return Math.round(value * 1e6) / 1e6;
  }

  function percentile(sorted, q) {
    var n = sorted.length;
    if (n === 0) return 0;
    if (n === 1) return sorted[0];
    var pos = (n - 1) * (q / 100);
    var lo = Math.floor(pos);
    var hi = Math.ceil(pos);
    var frac = pos - lo;
    return sorted[lo] + (sorted[hi] - sorted[lo]) * frac;
  }

  function summarize(values) {
    var n = values.length;
    if (n === 0) return null;
    var sorted = values.slice().sort(function (a, b) {
      return a - b;
    });
    var sum = 0;
    for (var i = 0; i < n; i++) sum += values[i];
    return {
      count: n,
      min: round3(sorted[0]),
      p50: round3(percentile(sorted, 50)),
      p90: round3(percentile(sorted, 90)),
      p95: round3(percentile(sorted, 95)),
      p99: round3(percentile(sorted, 99)),
      max: round3(sorted[n - 1]),
      mean: round3(sum / n)
    };
  }

  function describeValue(value) {
    var desc = {
      jsType: typeof value,
      tag: Object.prototype.toString.call(value),
      constructorName: value && value.constructor ? value.constructor.name : null,
      isArrayBuffer: value instanceof ArrayBuffer,
      isArrayBufferView: ArrayBuffer.isView(value)
    };
    if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) {
      desc.byteLength = value.byteLength;
    } else if (typeof value === 'string') {
      desc.length = value.length;
      desc.preview = value.slice(0, 160);
    } else if (value && typeof value === 'object') {
      desc.keys = Object.keys(value);
      try {
        desc.preview = JSON.stringify(value).slice(0, 240);
      } catch (error) {
        desc.preview = '<unserializable>';
      }
    }
    return desc;
  }

  function buildReport(status, S, canvas) {
    var rec = S.rec;
    var measure = S.measure;
    var n = rec.index.length;
    var paintSpanMs = 0;
    if (n > 1) {
      paintSpanMs = (rec.paintUnixMicros[n - 1] - rec.paintUnixMicros[0]) / 1000;
    }
    var achievedFps = paintSpanMs > 0 ? round3((n - 1) / (paintSpanMs / 1000)) : 0;

    var jpegSum = 0;
    for (var i = 0; i < n; i++) jpegSum += rec.jpegBytes[i];

    var warmup = S.streamInfo ? S.streamInfo.warmup : S.cfg ? S.cfg.warmup : null;
    var measuredPlanned = S.streamInfo ? S.streamInfo.measuredFrames : S.cfg ? S.cfg.frames : null;

    return {
      status: status,
      config: S.cfg,
      streamStart: S.streamInfo,
      channelShape: {
        firstMessage: S.firstMessageShape,
        firstBinaryFrame: S.firstFrameShape
      },
      clockSync: S.clockSync,
      display: {
        innerWidth: window.innerWidth,
        innerHeight: window.innerHeight,
        devicePixelRatio: window.devicePixelRatio,
        canvasWidth: canvas.width,
        canvasHeight: canvas.height,
        cssWidth: canvas.clientWidth,
        cssHeight: canvas.clientHeight
      },
      frames: {
        plannedTotal: S.streamInfo ? S.streamInfo.warmup + S.streamInfo.measuredFrames : null,
        warmupFrames: warmup,
        measuredPlanned: measuredPlanned,
        binaryMessagesReceived: S.binaryReceived,
        measuredRecorded: n,
        decodeErrors: S.decodeErrors,
        rafFallbackCount: S.rafFallbackCount,
        maxQueueDepth: S.maxQueueDepth,
        measuredJpegBytesAvg: n > 0 ? round3(jpegSum / n) : 0
      },
      stats: {
        percentiles: 'linear interpolation over the sorted samples, position = (n - 1) * q / 100',
        achievedFps: achievedFps,
        paintSpanMs: round3(paintSpanMs),
        endToEndMs: summarize(measure.endToEndMs),
        transportMs: summarize(measure.transportMs),
        decodeDrawMs: summarize(measure.decodeDrawMs),
        rafWaitMs: summarize(measure.rafWaitMs),
        decodePaintJsMs: summarize(measure.decodePaintJsMs),
        interArrivalMs: summarize(rec.interArrivalMs),
        naiveEndToEndMs: summarize(measure.naiveEndToEndMs),
        jpegBytes: summarize(rec.jpegBytes),
        queueDepth: summarize(rec.queueDepth)
      },
      raw: {
        index: rec.index,
        sendUnixMicros: rec.sendUnixMicros,
        recvUnixMicros: rec.recvUnixMicros,
        decodeUnixMicros: rec.decodeUnixMicros,
        drawDoneUnixMicros: rec.drawDoneUnixMicros,
        paintUnixMicros: rec.paintUnixMicros,
        jpegBytes: rec.jpegBytes,
        queueDepth: rec.queueDepth,
        interArrivalMs: rec.interArrivalMs,
        transportMs: measure.transportMs,
        decodeDrawMs: measure.decodeDrawMs,
        rafWaitMs: measure.rafWaitMs,
        decodePaintJsMs: measure.decodePaintJsMs,
        endToEndMs: measure.endToEndMs,
        naiveEndToEndMs: measure.naiveEndToEndMs
      }
    };
  }

  window.StrandisSpikeReport = {
    round3: round3,
    round6: round6,
    percentile: percentile,
    summarize: summarize,
    describeValue: describeValue,
    buildReport: buildReport
  };
})();

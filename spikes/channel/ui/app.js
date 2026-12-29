// Strandis Wave 0 spike: Tauri v2 Channel binary stream -> canvas measurement harness.
//
// Uses only the global Tauri API (app.withGlobalTauri = true): no bundler and
// no node_modules. Runs automatically on page load and reports back to Rust
// via `report_stats`, which writes RESULTS.json and exits the app.
//
// Wire format of the channel:
//   * one JSON control message: { type: "start", warmup, measuredFrames, ... }
//   * binary frames: [u64 LE sendUnixMicros][JPEG bytes] (delivered as ArrayBuffer)
//
// Clocks: Rust timestamps are UNIX_EPOCH microseconds. The JS wall clock is
// (performance.timeOrigin + performance.now()) * 1000, synchronised to Rust by
// pinging `clock_now` and using the lowest-RTT sample's midpoint offset.
// Latency = (jsPaintUnixMicros + offset) - sendUnixMicros.
//
// Per measured frame:
//   transport      = (recv + offset) - send
//   decode+draw    = drawDone - recv            (createImageBitmap + drawImage)
//   rAF wait       = paint - drawDone           (until the frame's rAF callback)
//   end-to-end     = (paint + offset) - send    (transport + decode + draw + rAF)
//   decode+paint   = paint - recv               (JS clock only, no sync needed)

(function () {
  'use strict';

  var tauri = window.__TAURI__;
  var R = window.StrandisSpikeReport;
  var canvas = document.getElementById('frame');
  var ctx = canvas.getContext('2d', { alpha: false });
  var overlay = document.getElementById('overlay');
  var HEADER_BYTES = 8;

  var S = {
    reported: false,
    pumping: false,
    cfg: null,
    streamInfo: null,
    clockSync: null,
    offsetUs: 0,
    firstMessageShape: null,
    firstFrameShape: null,
    binaryReceived: 0,
    decodeErrors: 0,
    pumpErrors: [],
    maxQueueDepth: 0,
    rafFallbackCount: 0,
    previousRecvUs: null,
    queue: [],
    rec: {
      index: [],
      sendUnixMicros: [],
      recvUnixMicros: [],
      decodeUnixMicros: [],
      drawDoneUnixMicros: [],
      paintUnixMicros: [],
      jpegBytes: [],
      queueDepth: [],
      interArrivalMs: []
    },
    measure: {
      transportMs: [],
      decodeDrawMs: [],
      rafWaitMs: [],
      decodePaintJsMs: [],
      endToEndMs: [],
      naiveEndToEndMs: []
    }
  };

  function setOverlay(text) {
    overlay.textContent = text;
  }

  function invoke(cmd, args) {
    return tauri.core.invoke(cmd, args);
  }

  function jsUnixMicros() {
    return Math.round((performance.timeOrigin + performance.now()) * 1000);
  }

  function toBytes(message) {
    if (message instanceof ArrayBuffer) return new Uint8Array(message);
    if (ArrayBuffer.isView(message)) {
      return new Uint8Array(message.buffer, message.byteOffset, message.byteLength);
    }
    // Defensive fallbacks in case a different channel encoding is observed.
    if (Array.isArray(message)) return Uint8Array.from(message);
    if (message && typeof message === 'object' && Array.isArray(message.data)) {
      return Uint8Array.from(message.data);
    }
    return null;
  }

  function nextPaint() {
    return new Promise(function (resolve) {
      var settled = false;
      function finish(fallback) {
        if (settled) return;
        settled = true;
        resolve({ micros: jsUnixMicros(), fallback: fallback });
      }
      if (typeof requestAnimationFrame === 'function') {
        requestAnimationFrame(function () {
          finish(false);
        });
        // Only fires when rAF is suspended (for example an occluded window).
        setTimeout(function () {
          finish(true);
        }, 200);
      } else {
        setTimeout(function () {
          finish(false);
        }, 0);
      }
    });
  }

  function recordFrame(item, decodeUs, drawDoneUs, paint, offsetUs) {
    var rec = S.rec;
    var measure = S.measure;
    rec.index.push(item.index);
    rec.sendUnixMicros.push(item.sendUnixMicros);
    rec.recvUnixMicros.push(item.recvUnixMicros);
    rec.decodeUnixMicros.push(decodeUs);
    rec.drawDoneUnixMicros.push(drawDoneUs);
    rec.paintUnixMicros.push(paint.micros);
    rec.jpegBytes.push(item.jpegBytes);
    rec.queueDepth.push(item.queueDepth);
    if (item.gapMs !== null) rec.interArrivalMs.push(R.round6(item.gapMs));

    measure.transportMs.push(R.round6((item.recvUnixMicros + offsetUs - item.sendUnixMicros) / 1000));
    measure.decodeDrawMs.push(R.round6((drawDoneUs - item.recvUnixMicros) / 1000));
    measure.rafWaitMs.push(R.round6((paint.micros - drawDoneUs) / 1000));
    measure.decodePaintJsMs.push(R.round6((paint.micros - item.recvUnixMicros) / 1000));
    measure.endToEndMs.push(R.round6((paint.micros + offsetUs - item.sendUnixMicros) / 1000));
    measure.naiveEndToEndMs.push(R.round6((paint.micros - item.sendUnixMicros) / 1000));
    if (paint.fallback) S.rafFallbackCount += 1;
  }

  function fail(error) {
    if (S.reported) return;
    S.reported = true;
    var message = error && error.stack ? String(error.stack) : String(error);
    setOverlay('error: ' + message);
    var report = R.buildReport('error', S, canvas);
    report.error = message;
    report.pumpErrors = S.pumpErrors.slice();
    invoke('report_stats', { payload: JSON.stringify(report) }).catch(function () {});
  }

  async function complete() {
    if (S.reported) return;
    S.reported = true;
    setOverlay('reporting');
    var payload = JSON.stringify(R.buildReport('ok', S, canvas));
    try {
      await invoke('report_stats', { payload: payload });
    } catch (error) {
      console.error('report_stats failed', error);
    }
  }

  async function pump() {
    if (S.pumping) return;
    S.pumping = true;
    try {
      while (S.queue.length > 0) {
        var item = S.queue.shift();
        var warmup = S.streamInfo ? S.streamInfo.warmup : S.cfg.warmup;
        var measuredTotal = S.streamInfo ? S.streamInfo.measuredFrames : S.cfg.frames;
        var blob = new Blob([item.bytes.subarray(HEADER_BYTES)], { type: 'image/jpeg' });
        var bitmap;
        try {
          bitmap = await createImageBitmap(blob);
        } catch (decodeError) {
          S.decodeErrors += 1;
          if (S.pumpErrors.length < 5) {
            S.pumpErrors.push('frame ' + item.index + ': ' + String(decodeError));
          }
          continue;
        }
        var decodeUs = jsUnixMicros();
        ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
        if (typeof bitmap.close === 'function') bitmap.close();
        var drawDoneUs = jsUnixMicros();

        if (item.index < warmup) {
          await nextPaint();
          continue;
        }

        var paint = await nextPaint();
        recordFrame(item, decodeUs, drawDoneUs, paint, S.offsetUs);
        var recorded = S.rec.index.length;
        if (recorded % 20 === 0 || recorded === 1) {
          setOverlay('frames ' + recorded + '/' + measuredTotal);
        }
        if (recorded >= measuredTotal) {
          await complete();
          return;
        }
      }
    } catch (error) {
      fail(error);
    } finally {
      S.pumping = false;
      if (!S.reported && S.queue.length > 0) pump();
    }
  }

  function onChannelMessage(message) {
    if (S.firstMessageShape === null) S.firstMessageShape = R.describeValue(message);
    var bytes = toBytes(message);

    if (bytes === null) {
      var parsed = message;
      if (typeof message === 'string') {
        try {
          parsed = JSON.parse(message);
        } catch (error) {
          parsed = null;
        }
      }
      if (parsed && parsed.type === 'start') {
        S.streamInfo = parsed;
        setOverlay('streaming 0/' + parsed.measuredFrames);
        return;
      }
      if (parsed && parsed.type === 'error') {
        fail(new Error('Rust stream error: ' + String(parsed.message)));
        return;
      }
      fail(new Error('Unsupported Channel message shape: ' + JSON.stringify(S.firstMessageShape)));
      return;
    }

    var recvUs = jsUnixMicros();
    if (S.firstFrameShape === null) S.firstFrameShape = R.describeValue(message);
    if (bytes.byteLength <= HEADER_BYTES) {
      fail(new Error('Binary message is shorter than the 8-byte timestamp header'));
      return;
    }
    var view = new DataView(bytes.buffer, bytes.byteOffset, HEADER_BYTES);
    var sendUs = Number(view.getBigUint64(0, true));
    var gapMs = S.previousRecvUs === null ? null : (recvUs - S.previousRecvUs) / 1000;
    S.previousRecvUs = recvUs;

    var frameIndex = S.binaryReceived;
    S.binaryReceived += 1;
    var depth = S.queue.length + 1;
    if (depth > S.maxQueueDepth) S.maxQueueDepth = depth;

    S.queue.push({
      index: frameIndex,
      sendUnixMicros: sendUs,
      recvUnixMicros: recvUs,
      bytes: bytes,
      jpegBytes: bytes.byteLength - HEADER_BYTES,
      queueDepth: depth,
      gapMs: gapMs
    });
    if (!S.pumping) pump();
  }

  async function syncClock() {
    var samples = [];
    var best = null;
    for (var i = 0; i < 7; i++) {
      var before = jsUnixMicros();
      var rustNow = await invoke('clock_now');
      var after = jsUnixMicros();
      var rtt = after - before;
      var mid = Math.round((before + after) / 2);
      var sample = { rustUnixMicros: rustNow, rttMicros: rtt, offsetMicros: rustNow - mid };
      samples.push(sample);
      if (!best || rtt < best.rttMicros) best = sample;
    }
    S.offsetUs = best.offsetMicros;
    S.clockSync = {
      method:
        '7 ping-pong calls to Rust clock_now; offset = rustUnixMicros - JS midpoint unix micros ' +
        'of the lowest-RTT sample; JS clock = (performance.timeOrigin + performance.now()) * 1000',
      offsetMicros: best.offsetMicros,
      offsetMs: R.round6(best.offsetMicros / 1000),
      bestRttMicros: best.rttMicros,
      samples: samples
    };
  }

  async function main() {
    if (!tauri || !tauri.core) {
      throw new Error('window.__TAURI__.core is not available; app.withGlobalTauri must be true');
    }
    if (!R) {
      throw new Error('report.js did not load before app.js');
    }
    S.cfg = await invoke('spike_config');
    canvas.width = S.cfg.width;
    canvas.height = S.cfg.height;
    setOverlay(
      'config ' +
        S.cfg.width +
        'x' +
        S.cfg.height +
        ' @ ' +
        S.cfg.fps +
        ' fps, quality ' +
        S.cfg.quality +
        ', frames ' +
        S.cfg.frames
    );

    await syncClock();

    var channel = new tauri.core.Channel();
    channel.onmessage = onChannelMessage;

    await invoke('start_stream', {
      channel: channel,
      frames: S.cfg.frames,
      width: S.cfg.width,
      height: S.cfg.height,
      fps: S.cfg.fps,
      quality: S.cfg.quality
    });
  }

  window.addEventListener('error', function (event) {
    fail(event.error || event.message || 'window error');
  });
  window.addEventListener('unhandledrejection', function (event) {
    fail(event.reason || 'unhandled rejection');
  });

  main().catch(fail);
})();

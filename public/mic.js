// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
class Mic extends AudioWorkletProcessor {
  constructor() {
    super();
    this.part = new Float32Array(320);
    this.at = 0;
  }
  process([input]) {
    const ch = input[0];
    if (!ch) return true;
    for (const v of ch) {
      this.part[this.at++] = v;
      if (this.at === this.part.length) {
        this.port.postMessage(this.part);
        this.part = new Float32Array(320);
        this.at = 0;
      }
    }
    return true;
  }
}
registerProcessor("mic", Mic);

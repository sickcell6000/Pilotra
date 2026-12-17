'use strict';

// Offline assertion for the observer image. An input with a pull-down at reset
// is distinct from an actively driven low. Only allow this startup sequence.
const {GPIOPinState: Pin} = require('rp2040js');

class PassiveCheck {
  constructor() {
    this.firstLow = undefined;
    this.resetSeen = false;
    this.highSeen = false;
  }
  observe(value, instruction) {
    if (value === Pin.Low) {
      if (this.firstLow === undefined) this.firstLow = instruction;
    } else if (value === Pin.InputPullDown && this.firstLow === undefined) {
      this.resetSeen = true;
    } else {
      if (value === Pin.High) this.highSeen = true;
      throw new Error('unexpected simulator state ' + (Pin[value] ?? value)
        + ' at instruction ' + instruction);
    }
  }
  checkReport() {
    if (!this.resetSeen || this.firstLow === undefined) {
      throw new Error('startup state sequence not established before first report');
    }
  }
}
module.exports = {PassiveCheck};

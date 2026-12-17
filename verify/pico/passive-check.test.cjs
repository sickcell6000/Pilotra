'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const {GPIOPinState: Pin} = require('rp2040js');
const {PassiveCheck} = require('./passive-check.cjs');

test('startup input then driven low, including duplicate notifications', () => {
  const watch = new PassiveCheck();
  watch.observe(Pin.InputPullDown,0);
  watch.observe(Pin.InputPullDown,1);
  watch.observe(Pin.Low,2);
  watch.observe(Pin.Low,3);
  watch.checkReport();
  assert.equal(watch.firstLow,2);
});
test('reset or an initial low alone does not prove initialization', () => {
  for (const initial of [Pin.Low, Pin.InputPullDown]) {
    const watch = new PassiveCheck();
    watch.observe(initial,0);
    assert.throws(() => watch.checkReport(),/startup/);
  }
});
test('high, floating, pull-up, bus keeper and unknown are rejected', () => {
  for (const v of [Pin.High,Pin.Input,Pin.InputPullUp,Pin.InputBusKeeper,-1]) {
    for (const phase of [[],[Pin.InputPullDown],[Pin.InputPullDown,Pin.Low]]) {
      const watch = new PassiveCheck();
      phase.forEach((q,i) => watch.observe(q,i));
      assert.throws(() => watch.observe(v,phase.length),/unexpected/);
      assert.equal(watch.highSeen,v===Pin.High);
    }
  }
});
test('returning to input after becoming low fails even between reports', () => {
  const watch = new PassiveCheck();
  watch.observe(Pin.InputPullDown,0);
  watch.observe(Pin.Low,1);
  assert.throws(() => watch.observe(Pin.InputPullDown,2),/unexpected/);
});

// The pads' battery helpers (ui/components/PadBattery.js), checked without Qt:
//   node tests/pad_battery_test.js
// What is shown for each state gilrs knows, and the alert levels with their once-per-passage rule.
"use strict"
const fs = require("fs")
const path = require("path")
const assert = require("assert")
const vm = require("vm")

const dir = path.join(__dirname, "..", "ui", "components")
const load = f => fs.readFileSync(path.join(dir, f), "utf8").replace(/^\.(pragma|import).*$/mg, "")
const ctx = { console }
vm.createContext(ctx)
vm.runInContext(load("PadBattery.js") + "; this.PB = { shows, label, alertLevel, nextAlert }", ctx)
const PB = ctx.PB
// Objects made in the other context: compared by value.
const same = (a, b) => assert.strictEqual(JSON.stringify(a), JSON.stringify(b))

// What is shown: a percent when the pad tells one, nothing for an unknown state.
assert.strictEqual(PB.shows({ kind: "discharging", percent: 42 }), true)
assert.strictEqual(PB.shows({ kind: "wired", percent: null }), false)
assert.strictEqual(PB.shows({ kind: "unknown", percent: null }), false)
assert.strictEqual(PB.shows(null), false)
assert.strictEqual(PB.label({ kind: "charging", percent: 80 }), "80 %")
assert.strictEqual(PB.label({ kind: "discharging", percent: 42.6 }), "43 %")
assert.strictEqual(PB.label({ kind: "wired", percent: null }), "")
assert.strictEqual(PB.label(undefined), "")

// The alert levels: under 15 % low, under 5 % critical, nothing above or unknown.
assert.strictEqual(PB.alertLevel(20), null)
assert.strictEqual(PB.alertLevel(15), null) // below 15 %: exactly 15 does not alert
assert.strictEqual(PB.alertLevel(14), "low")
assert.strictEqual(PB.alertLevel(5), "low") // and exactly 5 is still only low
assert.strictEqual(PB.alertLevel(4), "critical")
assert.strictEqual(PB.alertLevel(null), null)

// One toast per pad per passage under a level; back above 20 % the pad may alert again.
let d = PB.nextAlert(42, null)
same(d, { toast: null, alerted: null })
d = PB.nextAlert(12, null)
same(d, { toast: "low", alerted: "low" })
// The same passage does not alert twice.
d = PB.nextAlert(10, d.alerted)
same(d, { toast: null, alerted: "low" })
// Going under 5 % is a second alert, even right after the first.
d = PB.nextAlert(3, d.alerted)
same(d, { toast: "critical", alerted: "critical" })
d = PB.nextAlert(2, d.alerted)
same(d, { toast: null, alerted: "critical" })
// Charged back above 20 %: the flag clears, a new passage alerts again.
d = PB.nextAlert(25, d.alerted)
same(d, { toast: null, alerted: null })
d = PB.nextAlert(14, d.alerted)
same(d, { toast: "low", alerted: "low" })
// An unknown level never alerts.
d = PB.nextAlert(null, null)
same(d, { toast: null, alerted: null })

console.log("pad battery helpers: ok")
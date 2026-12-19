// The temperatures for a ui-chart: one message per sensor.
// Input: c3-temperature, for example
//   { board: 36.0, remote: 34.8, lm77_48: 39.0, max: 39.0 }
// Output: topic = the sensor, payload = the temperature.

const series = [];
for (const [sensor, celsius] of Object.entries(msg.payload)) {
    if (sensor !== "max") {
        series.push({ topic: sensor, payload: celsius });
    }
}

// Several messages on one output: an array in an array.
return [series];

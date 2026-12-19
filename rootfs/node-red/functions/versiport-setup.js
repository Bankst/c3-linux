// The setup of the versiports for the I/O page: all eight
// as digital inputs with the pull-up, so that an input on
// ground reads true.
// Output: one c3-signal request with all the values.
// c3hwd sets them again by itself after a restart of the
// I/O processor.

const VERSIPORTS = 8;

const request = {};
for (let n = 1; n <= VERSIPORTS; n++) {
    request[`versiport.${n}.mode`] = "din";
    request[`versiport.${n}.pullup`] = true;
}

return { payload: request };

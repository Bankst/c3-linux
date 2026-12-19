// The setup of the inputs of this example: I/O 1 and I/O 2
// as digital inputs with the pull-up, so that an input on
// ground (G) reads true.
// Output: one c3-signal request with all the values.

const request = {
    "versiport.1.mode": "din",
    "versiport.1.pullup": true,
    "versiport.2.mode": "din",
    "versiport.2.pullup": true,
};

return { payload: request };

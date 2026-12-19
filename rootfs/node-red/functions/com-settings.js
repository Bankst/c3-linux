// The baud rate from the dropdown, as the settings of a
// COM port (c3-com takes msg.config).
// The other settings stay at 8N1, no handshake.

return {
    config: {
        baud: Number(msg.payload),
        parity: "none",
        data_bits: 8,
        stop_bits: 1,
        handshake: "none",
    },
};

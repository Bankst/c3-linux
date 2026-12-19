// A line from the send field of a COM port.
// Add a carriage return: most serial devices expect one at
// the end of a command.

if (!msg.payload) {
    return null; // an empty line
}

msg.payload += "\r";
return msg;

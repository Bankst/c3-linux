// Sends the code that part 4 learned.
// Output: the Pronto code, for c3-ir-out.

const code = flow.get("learnedCode");
if (!code) {
    node.warn("No code yet: click \"learn a key\" first");
    return null;
}
return { payload: code };

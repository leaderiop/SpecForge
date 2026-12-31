/**
 * The one door through which the extension hands text to a person: the tree, a picker, a notification, the status
 * bar and the graph's webview. Each C0 control but a tab, DEL, each C1 control and each bidirectional control or line
 * separator is written as its visible escape, as the host's `remedy::printable` writes it (`\n`, `\r`, `\u{1b}`,
 * `\u{202e}`), so text a project or a source file wrote cannot reorder, hide or forge what is shown. Ids, paths and
 * fields stay raw where they are data: what the extension navigates by and sends back. What it shows of the language
 * server's views is their display members, which the server masked and escaped before any cut (D-27(4)); this door
 * escapes them again, a change of nothing.
 *
 * It names nothing outside its own body, so the graph's webview runs this same function from its source.
 */
export function shown(text: unknown): string {
  return String(text).replace(
    /[\u0000-\u0008\u000a-\u001f\u007f-\u009f\u061c\u200e\u200f\u2028\u2029\u202a-\u202e\u2066-\u2069]/gu,
    (c) => (c === "\n" ? "\\n" : c === "\r" ? "\\r" : "\\u{" + c.charCodeAt(0).toString(16) + "}")
  );
}

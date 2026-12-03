// Client message ids (`docs/UI.md` §10): UUID v4, valid per the protocol
// (alphanumerics and `-`, 36 bytes).

export function newClientMsgId(): string {
  return crypto.randomUUID();
}

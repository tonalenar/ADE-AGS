import { describe, expect, it } from "vitest";

import { accountConnectOffer, accountFormMode, programPresent } from "../accountConnect";

describe("accountConnectOffer", () => {
  it("deixa ligar o Claude por API key mesmo sem o programa", () => {
    expect(accountConnectOffer("claude-code", false)).toEqual({ kind: "api-key", login: false });
    expect(accountFormMode("claude-code", false)).toBe("api-key");
  });

  it("oferece login e API key quando o Claude ou o Codex estão na máquina", () => {
    expect(accountConnectOffer("claude-code", true)).toEqual({ kind: "api-key", login: true });
    expect(accountFormMode("claude-code", true)).toBe("both");
    expect(accountConnectOffer("codex", true)).toEqual({ kind: "dialog" });
    expect(accountFormMode("codex", true)).toBe("both");
  });

  it("não abre o login do Codex nem do OpenCode sem o programa", () => {
    expect(accountConnectOffer("codex", false)).toEqual({ kind: "program" });
    expect(accountFormMode("codex", false)).toBe("blocked");
    expect(accountConnectOffer("opencode", false)).toEqual({ kind: "program" });
    expect(accountFormMode("opencode", false)).toBe("blocked");
    expect(accountConnectOffer("opencode", true)).toEqual({ kind: "dialog" });
    expect(accountFormMode("opencode", true)).toBe("login");
  });

  it("pede o login do Cursor Agent quando o programa está na máquina", () => {
    expect(accountConnectOffer("cursor", true)).toEqual({ kind: "cli-login" });
    expect(accountFormMode("cursor", true)).toBe("blocked");
    expect(accountConnectOffer("cursor", false)).toEqual({ kind: "program" });
    expect(accountFormMode("cursor", false)).toBe("blocked");
  });

  it("aceita o programa quando a lista já o viu e o cadastro ainda não", () => {
    expect(programPresent(false, true)).toBe(true);
    expect(accountFormMode("codex", programPresent(false, true))).toBe("both");
    expect(programPresent(false, false)).toBe(false);
    expect(programPresent(true, false)).toBe(true);
    expect(programPresent(true, true)).toBe(true);
  });

  it("leva o Antigravity ao OAuth do app e os demais ao aviso do programa", () => {
    expect(accountConnectOffer("antigravity", false)).toEqual({ kind: "oauth" });
    expect(accountConnectOffer("antigravity", true)).toEqual({ kind: "oauth" });
    expect(accountFormMode("antigravity", false)).toBe("blocked");
    expect(accountFormMode("antigravity", true)).toBe("blocked");
    expect(accountConnectOffer("gemini-cli", false)).toEqual({ kind: "program" });
    expect(accountConnectOffer("gemini-cli", true)).toEqual({ kind: "found" });
    expect(accountConnectOffer("kimi-code", true)).toEqual({ kind: "found" });
    expect(accountConnectOffer("hermes", false)).toEqual({ kind: "program" });
    expect(accountFormMode("gemini-cli", true)).toBe("blocked");
    expect(accountFormMode("kimi-code", false)).toBe("blocked");
  });

  it("trata agentes desconhecidos, customizados ou IDs vazios", () => {
    expect(accountConnectOffer("custom-agent", false)).toEqual({ kind: "program" });
    expect(accountConnectOffer("custom-agent", true)).toEqual({ kind: "found" });
    expect(accountFormMode("custom-agent", false)).toBe("blocked");
    expect(accountFormMode("custom-agent", true)).toBe("blocked");

    expect(accountConnectOffer("", false)).toEqual({ kind: "program" });
    expect(accountConnectOffer("", true)).toEqual({ kind: "found" });
    expect(accountFormMode("", false)).toBe("blocked");
    expect(accountFormMode("", true)).toBe("blocked");
  });

  it("respeita sensibilidade exata de identificador para ofertas especiais", () => {
    expect(accountConnectOffer("Claude-Code", true)).toEqual({ kind: "found" });
    expect(accountConnectOffer("CODEX", true)).toEqual({ kind: "found" });
    expect(accountConnectOffer("Antigravity", false)).toEqual({ kind: "program" });
  });
});

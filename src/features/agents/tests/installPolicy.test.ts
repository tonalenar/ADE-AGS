import { describe, expect, it } from "vitest";

import { installRowState, type AgentInstallOffer } from "../installPolicy";

const offer = (patch: Partial<AgentInstallOffer>): AgentInstallOffer => ({
  agentId: "codex",
  canInstall: false,
  needsRuntime: false,
  manual: null,
  ...patch,
});

describe("installRowState", () => {
  it("não oferece instalação para quem já está na máquina", () => {
    expect(installRowState(true, offer({ canInstall: true }), false)).toEqual({ kind: "none" });
    expect(installRowState(true, offer({ canInstall: true }), true)).toEqual({ kind: "none" });
    expect(installRowState(true, offer({ manual: "brew install foo" }), false)).toEqual({ kind: "none" });
    expect(installRowState(true, offer({ needsRuntime: true }), false)).toEqual({ kind: "none" });
    expect(installRowState(true, undefined, false)).toEqual({ kind: "none" });
  });

  it("mostra o botão só quando a ADE conhece o pacote", () => {
    expect(installRowState(false, offer({ canInstall: true }), false)).toEqual({ kind: "button", enabled: true });
    expect(installRowState(false, offer({ canInstall: true }), true)).toEqual({ kind: "button", enabled: false });
  });

  it("mostra o comando manual, o runtime ou o aplicativo", () => {
    expect(installRowState(false, offer({ manual: "npm install -g @opencode/cli" }), false)).toEqual({
      kind: "manual",
      command: "npm install -g @opencode/cli",
    });
    expect(installRowState(false, offer({ needsRuntime: true }), false)).toEqual({ kind: "runtime" });
    expect(installRowState(false, offer({}), false)).toEqual({ kind: "app" });
    expect(installRowState(false, undefined, false)).toEqual({ kind: "none" });
  });

  it("respeita a ordem estrita de precedência entre canInstall, manual e needsRuntime", () => {
    // canInstall vence manual e needsRuntime
    expect(
      installRowState(
        false,
        offer({ canInstall: true, manual: "npm i -g @pkg", needsRuntime: true }),
        false,
      ),
    ).toEqual({ kind: "button", enabled: true });

    // manual vence needsRuntime quando canInstall é falso
    expect(
      installRowState(
        false,
        offer({ canInstall: false, manual: "curl -fsSL https://...", needsRuntime: true }),
        false,
      ),
    ).toEqual({ kind: "manual", command: "curl -fsSL https://..." });
  });

  it("mantém o estado busy restrito à habilitação do botão", () => {
    // busy=true não altera o retorno dos modos não-botão
    expect(installRowState(false, offer({ manual: "cargo install foo" }), true)).toEqual({
      kind: "manual",
      command: "cargo install foo",
    });
    expect(installRowState(false, offer({ needsRuntime: true }), true)).toEqual({ kind: "runtime" });
    expect(installRowState(false, offer({}), true)).toEqual({ kind: "app" });
    expect(installRowState(false, undefined, true)).toEqual({ kind: "none" });
  });

  it("trata comando manual vazio como ausente e avança na cadeia", () => {
    expect(installRowState(false, offer({ manual: "", needsRuntime: true }), false)).toEqual({
      kind: "runtime",
    });
    expect(installRowState(false, offer({ manual: "", needsRuntime: false }), false)).toEqual({
      kind: "app",
    });
  });

  it("opera de forma agnóstica ao identificador do agente", () => {
    for (const agentId of ["claude-code", "antigravity", "custom-cli", ""]) {
      expect(installRowState(false, offer({ agentId, canInstall: true }), false)).toEqual({
        kind: "button",
        enabled: true,
      });
      expect(installRowState(false, offer({ agentId, canInstall: false, needsRuntime: true }), false)).toEqual({
        kind: "runtime",
      });
    }
  });
});

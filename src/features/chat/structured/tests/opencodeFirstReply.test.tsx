// @vitest-environment happy-dom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const runtime = vi.hoisted(() => ({
  listen: null as null | ((event: string, handler: (event: { payload: unknown }) => void) => void),
}));

vi.mock("@tauri-apps/api/core", () => import("@/test/invokeMock").then((m) => m.tauriCoreMock()));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (event: string, handler: (event: { payload: unknown }) => void) => {
    runtime.listen?.(event, handler);
    return () => undefined;
  },
}));
vi.mock("react-i18next", () => ({ useTranslation: () => ({ t: (key: string) => key, i18n: { language: "pt-BR" } }) }));
vi.mock("@/shared/ui/LazyMarkdown", () => ({ Markdown: ({ content }: { content: string }) => <p>{content}</p> }));
vi.mock("@/shared/ui/Markdown", () => ({ Markdown: ({ content }: { content: string }) => <p>{content}</p> }));
vi.mock("../LiveActivity", () => ({ PlanCard: () => null }));
vi.mock("../ChatComposer", () => ({ ChatComposer: () => null }));
vi.mock("../AgentModelPicker", () => ({ AgentModelPicker: () => null }));
vi.mock("../ThreadAccountMenu", () => ({ ThreadAccountMenu: () => null }));
vi.mock("../ChatFrame", () => ({
  ChatFrame: ({ list }: { list: (inset: number) => React.ReactNode }) => <>{list(0)}</>,
}));
vi.mock("../NewConversation", () => ({ ContextStrip: () => null }));
vi.mock("../team/TeamComposer", () => ({ useTeamComposer: () => null }));
vi.mock("../team/TeamThreadFeed", () => ({ TeamThreadFeed: () => null }));
vi.mock("../HarnessRunFeed", () => ({ HarnessRunFeed: () => null }));
vi.mock("../permissions/PermissionCard", () => ({ PermissionCard: () => null }));
vi.mock("@/features/agents/useAvailableAgents", () => ({ useAvailableAgents: () => [{ id: "opencode", label: "OpenCode", command: "opencode", available: true }] }));
vi.mock("../AgentSwitchDialog", () => ({ AgentSwitchDialog: () => null }));
vi.mock("../LogFailureNotice", () => ({ LogFailureNotice: () => null }));

import { invokeMock, useInvokeMock } from "@/test/invokeMock";
import type { ConversationCard } from "../../chatModel";
import { StructuredConversationView } from "../StructuredConversationView";
import type { ThreadEvent } from "../model";
import { startStructured, startThread, useStructured } from "../store";
import type { ThreadRow } from "../ipc";

useInvokeMock();

// @ts-expect-error Flag global do React para act em happy-dom
globalThis.IS_REACT_ACT_ENVIRONMENT = true;

const thread: ThreadRow = {
  id: "opencode-first", agentId: "opencode", cwd: "/p/ade", title: "Primeira pergunta", model: null, effort: null,
  access: "ask", accountId: null, state: "active", createdAt: 1, updatedAt: 1,
};
const card: ConversationCard = {
  tabId: "thread:opencode-first", title: thread.title, project: "ade", cwd: thread.cwd, branch: null,
  isWorktree: false, agentId: "opencode", agentLabel: "OpenCode", starting: false, active: true, openedAt: 1,
};

let root: Root;
let host: HTMLDivElement;
let emit: ((event: ThreadEvent) => void) | null;

beforeEach(() => {
  emit = null;
  runtime.listen = (event, handler) => {
    if (event === "cc-chat-thread") emit = (payload) => handler({ payload });
  };
  useStructured.setState({ threads: [], live: {}, goals: {}, goalNotices: {}, hydrated: {}, hydrateErrors: {}, logFailures: {}, answerErrors: {}, arrivalSeq: 0, requestArrivalSeq: {} });
  invokeMock.on("chat_threads", () => []);
  invokeMock.on("chat_thread_create", () => thread);
  invokeMock.on("chat_thread_send", () => undefined);
  invokeMock.on("chat_thread_items", () => []);
  invokeMock.on("chat_thread_requests", () => []);
  invokeMock.on("chat_thread_status", () => ({ alive: true, working: false }));
  invokeMock.on("chat_thread_goal_get", () => null);
  invokeMock.on("chat_thread_provider_config", () => null);
  invokeMock.on("chat_thread_compact_context", () => undefined);
  invokeMock.on("chat_thread_auto_compact_on_return", () => false);
  invokeMock.on("chat_team_list", () => []);
  invokeMock.on("harness_capability_matrix", () => []);
  invokeMock.on("list_skills", () => []);
  invokeMock.on("list_always_on_skills", () => []);
  invokeMock.on("screen_recording_status", () => null);
  invokeMock.on("run_roster", () => ({ agents: [] }));
  invokeMock.on("pool_list_all", () => []);
  invokeMock.on("chat_prompt_stashes_list", () => []);
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});

afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  runtime.listen = null;
});

describe("primeira resposta do OpenCode no chat estruturado", () => {
  it("cria a conversa nova e renderiza os eventos ACP até a primeira resposta", async () => {
    await act(async () => { startStructured(); });
    await act(async () => { await startThread({
      agentId: "opencode", cwd: thread.cwd, title: thread.title, model: null, effort: null, access: "ask", accountId: null,
    }, "Oi, OpenCode"); });
    expect(emit).not.toBeNull();

    await act(async () => {
      root.render(<StructuredConversationView card={card} thread={thread} />);
    });
    await act(async () => {});

    await act(async () => { emit!({ type: "phase", threadId: thread.id, phase: "working" }); });
    await act(async () => { emit!({ type: "item", threadId: thread.id, item: { kind: "user", id: "user-1", text: "Oi, OpenCode" } }); });
    await act(async () => { emit!({ type: "delta", threadId: thread.id, itemId: "assistant-1", delta: "Olá!", kind: "assistant" }); });
    await act(async () => { emit!({ type: "item", threadId: thread.id, item: { kind: "tool", id: "read-1", tool: "read", path: "/p/a.ts", label: "a.ts", status: "done" } }); });
    await act(async () => { emit!({ type: "item", threadId: thread.id, item: { kind: "tool", id: "read-2", tool: "read", path: "/p/b.ts", label: "b.ts", status: "done" } }); });
    await act(async () => { emit!({ type: "item", threadId: thread.id, item: { kind: "assistant", id: "assistant-1", text: "Olá!" } }); });
    await act(async () => { emit!({ type: "item", threadId: thread.id, item: { kind: "turnEnd", id: "end-1", durationMs: 500 } }); });
    await act(async () => { emit!({ type: "phase", threadId: thread.id, phase: "idle" }); });

    expect(host.textContent).toContain("Olá!");
    expect(useStructured.getState().live[thread.id]?.phase).toBe("idle");
    expect(useStructured.getState().live[thread.id]?.items).toHaveLength(5);
    expect(useStructured.getState().live[thread.id]?.drafts).toEqual([]);
  });
});

import { MessageSquarePlus, Settings } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Composer } from '@/components/Composer';
import { MessageThread, type ChatMessage } from '@/components/MessageThread';
import { SettingsDrawer } from '@/components/SettingsDrawer';
import { Button } from '@/components/ui/button';
import {
  createAuraGatewayAdapter,
} from '@/lib/aura-gateway-adapter';
import { formatChatError } from '@/lib/settings';
import { listActiveAgents, type AgentSource } from '@/lib/sources';
import { cn } from '@/lib/utils';
import { useChatSettings } from '@/stores/settings';

export function App() {
  const tenantId = useChatSettings((s) => s.tenantId);
  const principalId = useChatSettings((s) => s.principalId);
  const adminBearer = useChatSettings((s) => s.adminBearer);
  const hydrate = useChatSettings((s) => s.hydrate);

  const [agents, setAgents] = useState<AgentSource[]>([]);
  const [agentName, setAgentName] = useState('research-agent');
  const [agentVersion, setAgentVersion] = useState('1-nodejs');
  const [sessionId, setSessionId] = useState(() => `sess-${crypto.randomUUID()}`);
  const [input, setInput] = useState('');
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [abort, setAbort] = useState<AbortController | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  useEffect(() => {
    hydrate();
  }, [hydrate]);

  useEffect(() => {
    let cancelled = false;
    listActiveAgents({ tenantId, adminBearer }).then((list) => {
      if (cancelled) return;
      setAgents(list);
      if (list[0]) {
        setAgentName(list[0].name);
        setAgentVersion(list[0].version);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [tenantId, adminBearer]);

  const adapter = useMemo(
    () =>
      createAuraGatewayAdapter({
        gatewayBase: '/agent',
        headers: { tenantId, principalId },
      }),
    [tenantId, principalId],
  );

  async function onSend() {
    const text = input.trim();
    if (!text || busy) return;
    setError(null);
    setInput('');
    const userMsg: ChatMessage = {
      id: crypto.randomUUID(),
      role: 'user',
      content: [{ type: 'text', text }],
    };
    const asstId = crypto.randomUUID();
    setMessages((m) => [
      ...m,
      userMsg,
      { id: asstId, role: 'assistant', content: [] },
    ]);
    setBusy(true);
    const ac = new AbortController();
    setAbort(ac);
    try {
      for await (const y of adapter.run(
        {
          agent: agentName,
          version: agentVersion,
          text,
          sessionId,
        },
        ac.signal,
      )) {
        setMessages((m) =>
          m.map((row) =>
            row.id === asstId ? { ...row, content: y.content } : row,
          ),
        );
      }
    } catch (err) {
      setError(formatChatError(err));
    } finally {
      setBusy(false);
      setAbort(null);
    }
  }

  function onAgentChange(value: string) {
    const [name, version] = value.split('::');
    setAgentName(name || 'research-agent');
    setAgentVersion(version || '1-nodejs');
    setSessionId(`sess-${crypto.randomUUID()}`);
  }

  function onNewChat() {
    abort?.abort();
    setMessages([]);
    setError(null);
    setInput('');
    setBusy(false);
    setAbort(null);
    setSessionId(`sess-${crypto.randomUUID()}`);
  }

  return (
    <div className="flex min-h-screen flex-col bg-[radial-gradient(circle_at_top_left,_#eef2ff,_transparent_42%),linear-gradient(165deg,#f8fafc,#e2e8f0)]">
      <header className="flex flex-wrap items-center gap-3 border-b border-neutral-200/80 bg-white/70 px-4 py-3 backdrop-blur">
        <div className="min-w-0 flex-1">
          <h1 className="font-[family-name:var(--font-display)] text-xl font-semibold tracking-tight text-neutral-900">
            Aura Chat
          </h1>
          <p className="text-xs text-neutral-500">Gateway invoke + SSE</p>
        </div>
        <label className="grid gap-1 text-xs text-neutral-500">
          Agent
          <select
            className="h-9 min-w-[12rem] rounded-md border border-neutral-300 bg-white px-2 text-sm text-neutral-900"
            value={`${agentName}::${agentVersion}`}
            onChange={(e) => onAgentChange(e.target.value)}
          >
            {agents.map((a) => (
              <option key={a.id} value={`${a.name}::${a.version}`}>
                {a.name} @ {a.version}
              </option>
            ))}
            {!agents.some(
              (a) => a.name === agentName && a.version === agentVersion,
            ) && (
              <option value={`${agentName}::${agentVersion}`}>
                {agentName} @ {agentVersion}
              </option>
            )}
          </select>
        </label>
        <Button type="button" variant="outline" size="sm" onClick={onNewChat}>
          <MessageSquarePlus className="size-3.5" />
          New chat
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => setSettingsOpen(true)}
        >
          <Settings className="size-3.5" />
          Settings
        </Button>
      </header>

      <main className="mx-auto flex w-full max-w-3xl flex-1 flex-col overflow-hidden">
        <MessageThread messages={messages} busy={busy} />
        {error && (
          <p className={cn('px-4 text-sm text-red-600')} role="alert">
            {error}
          </p>
        )}
        <Composer
          value={input}
          busy={busy}
          onChange={setInput}
          onSend={onSend}
          onStop={() => abort?.abort()}
        />
      </main>

      <SettingsDrawer
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
      />
    </div>
  );
}

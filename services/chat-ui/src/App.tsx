import { useEffect, useMemo, useState } from 'react';
import {
  createAuraGatewayAdapter,
  type ContentPart,
} from './lib/aura-gateway-adapter';
import { listActiveAgents, type AgentSource } from './lib/sources';

type ChatMessage = {
  id: string;
  role: 'user' | 'assistant';
  content: ContentPart[];
};

const LAB_TENANT = '11111111-1111-4111-8111-111111111111';

function textOf(parts: ContentPart[]): string {
  return parts
    .filter((p) => p.type === 'text')
    .map((p) => (p.type === 'text' ? p.text : ''))
    .join('');
}

export function App() {
  const [tenantId, setTenantId] = useState(LAB_TENANT);
  const [principalId, setPrincipalId] = useState('chat-lab');
  const [adminBearer, setAdminBearer] = useState('ops-dev-token');
  const [agents, setAgents] = useState<AgentSource[]>([]);
  const [agentName, setAgentName] = useState('research-agent');
  const [agentVersion, setAgentVersion] = useState('1-nodejs');
  const [sessionId, setSessionId] = useState(() => `sess-${crypto.randomUUID()}`);
  const [input, setInput] = useState('');
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [abort, setAbort] = useState<AbortController | null>(null);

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
      if ((err as Error).name === 'AbortError') {
        setError('stopped');
      } else {
        setError(String((err as Error).message || err));
      }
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

  return (
    <div className="app">
      <header>
        <h1 className="brand">Aura Chat</h1>
        <p className="sub">Gateway invoke + SSE · not Admin ops</p>
      </header>

      <section className="bar">
        <label>
          Tenant
          <input value={tenantId} onChange={(e) => setTenantId(e.target.value)} />
        </label>
        <label>
          Principal
          <input
            value={principalId}
            onChange={(e) => setPrincipalId(e.target.value)}
          />
        </label>
        <label>
          Admin bearer (catalog)
          <input
            value={adminBearer}
            onChange={(e) => setAdminBearer(e.target.value)}
          />
        </label>
        <label>
          Agent
          <select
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
        <label>
          Version (manual)
          <input
            value={agentVersion}
            onChange={(e) => {
              setAgentVersion(e.target.value);
              setSessionId(`sess-${crypto.randomUUID()}`);
            }}
          />
        </label>
      </section>

      <section className="thread">
        {messages.map((m) => (
          <article key={m.id} className={`msg ${m.role}`}>
            <div className="role">{m.role}</div>
            <div>{textOf(m.content) || (m.role === 'assistant' && busy ? '…' : '')}</div>
            {m.content
              .filter((p) => p.type === 'tool-call')
              .map((p) =>
                p.type === 'tool-call' ? (
                  <div key={p.toolCallId} className="tool">
                    tool {p.toolName}: {p.status}
                  </div>
                ) : null,
              )}
          </article>
        ))}
      </section>

      {error && <p className="error">{error}</p>}

      <section className="composer">
        <textarea
          value={input}
          placeholder="Message…"
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) onSend();
          }}
        />
        <div className="actions">
          <button type="button" disabled={busy || !input.trim()} onClick={onSend}>
            Send
          </button>
          <button
            type="button"
            className="secondary"
            disabled={!busy}
            onClick={() => abort?.abort()}
          >
            Stop
          </button>
        </div>
      </section>
    </div>
  );
}

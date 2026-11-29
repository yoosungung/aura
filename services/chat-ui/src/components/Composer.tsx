import { Send, Square } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';

export type ComposerProps = {
  value: string;
  busy: boolean;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
};

export function Composer({
  value,
  busy,
  onChange,
  onSend,
  onStop,
}: ComposerProps) {
  return (
    <section className="composer-press border-t border-neutral-200 bg-white/80 px-4 py-3 backdrop-blur">
      <Textarea
        value={value}
        placeholder="Message… (Enter to send, Shift+Enter for newline)"
        className="min-h-[88px] resize-y"
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            onSend();
          }
        }}
      />
      <div className="mt-2 flex items-center justify-end gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={!busy}
          onClick={onStop}
        >
          <Square className="size-3.5 fill-current" />
          Stop
        </Button>
        <Button
          type="button"
          disabled={busy || !value.trim()}
          onClick={onSend}
        >
          <Send className="size-3.5" />
          Send
        </Button>
      </div>
    </section>
  );
}

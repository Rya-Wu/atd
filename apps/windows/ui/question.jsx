import { Button } from '@atd/ui/components/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogFooter,
} from '@atd/ui/components/dialog';

export function Question({ question, close }) {
  if (!question) return null;
  function answer(value) {
    close();
    question.answer(value);
  }
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) answer(false);
      }}
    >
      <DialogContent
        overlayClassName="bg-foreground/15"
        className="max-h-11/12 gap-5 overflow-auto bg-background p-5 sm:max-w-sm"
      >
        <DialogHeader className="gap-2 text-left">
          <DialogTitle className="pr-7 text-base">{question.title}</DialogTitle>
          <DialogDescription className="whitespace-pre-wrap break-words text-sm leading-6">
            {question.text}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter className="flex-row flex-wrap justify-end">
          <Button variant="outline" onClick={() => answer(false)}>
            取消
          </Button>
          {question.other && (
            <Button variant="secondary" onClick={() => answer('other')}>
              {question.other}
            </Button>
          )}
          <Button onClick={() => answer(true)}>{question.action || '继续'}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

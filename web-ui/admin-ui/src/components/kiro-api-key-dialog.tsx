// Copyright (c) 2026 Harllan He. Licensed under MIT.
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { KeyRound, UserRoundPlus } from 'lucide-react'
import { toast } from '@/lib/toast'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Field, Section } from '@/components/credential-form-kit'
import { useAddCredential } from '@/hooks/use-credentials'
import { extractErrorMessage } from '@/lib/utils'

interface KiroApiKeyDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
}

/**
 * 用 Kiro API Key（`ksk_...`）添加账号。
 *
 * 上游 v3.6.10 移除了「手动粘贴 refreshToken」的通用建号弹窗，把建号收敛到
 * Social / 设备码登录与 KAM 导入；但 API Key 凭据没有 OAuth 流程可走，
 * 因此单独保留这个只填 Key 的入口（fork 独有能力）。
 */
export function KiroApiKeyDialog({ open, onOpenChange }: KiroApiKeyDialogProps) {
  const { t } = useTranslation()
  const [apiKey, setApiKey] = useState('')
  const [email, setEmail] = useState('')
  const [priority, setPriority] = useState('0')
  const { mutate, isPending } = useAddCredential()

  const resetForm = () => {
    setApiKey('')
    setEmail('')
    setPriority('0')
  }

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    if (!apiKey.trim()) {
      toast.error(t('credentials.toastKiroApiKeyRequired'))
      return
    }
    mutate(
      {
        authMethod: 'api_key',
        kiroApiKey: apiKey.trim(),
        email: email.trim() || undefined,
        priority: parseInt(priority) || 0,
      },
      {
        onSuccess: (data) => {
          toast.success(data.message)
          onOpenChange(false)
          resetForm()
        },
        onError: (error: unknown) => {
          toast.error(t('credentials.toastAddFailed', { message: extractErrorMessage(error) }))
        },
      }
    )
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="grid size-[34px] shrink-0 place-items-center rounded-[9px] bg-brand-soft text-brand">
              <UserRoundPlus className="size-4" aria-hidden="true" />
            </span>
            <DialogTitle>{t('credentials.kiroApiKeyTitle')}</DialogTitle>
          </div>
          <DialogDescription>{t('credentials.kiroApiKeyDesc')}</DialogDescription>
        </DialogHeader>

        <form onSubmit={handleSubmit} className="space-y-5">
          <Section icon={KeyRound} title={t('credentials.sectionCore')}>
            <Field label={t('credentials.authMethod_api_key')} htmlFor="kiro-api-key" required>
              <Input
                id="kiro-api-key"
                type="password"
                prefix={<KeyRound className="size-[13px]" />}
                placeholder="ksk_…"
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                disabled={isPending}
              />
            </Field>

            <Field label={t('credentials.emailLabel')} htmlFor="kiro-api-key-email">
              <Input
                id="kiro-api-key-email"
                type="text"
                placeholder={t('credentials.emailPlaceholderAdd')}
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                disabled={isPending}
              />
            </Field>

            <Field label={t('credentials.apiKeyPriorityLabel')} htmlFor="kiro-api-key-priority">
              <Input
                id="kiro-api-key-priority"
                type="number"
                min="0"
                value={priority}
                onChange={(e) => setPriority(e.target.value)}
                disabled={isPending}
              />
            </Field>
          </Section>

          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
              disabled={isPending}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" disabled={isPending || !apiKey.trim()}>
              {isPending ? t('credentials.apiKeyAddingButton') : t('credentials.apiKeyAddButton')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
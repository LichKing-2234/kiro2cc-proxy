// Copyright (c) 2026 Harllan He. Licensed under MIT.
import { useTranslation } from 'react-i18next'
import { ChevronRight, KeyRound, ShieldCheck, UserRoundPlus } from 'lucide-react'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { useDialogReturnFocus } from '@/hooks/use-dialog-return-focus'

interface KiroLoginChoiceDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  onChooseSocial: () => void
  onChooseDevice: () => void
  onChooseApiKey: () => void
}

/**
 * 登录方式选择弹窗：点击后进入对应建号流程。
 *
 * 第三个入口「Kiro API Key」是 fork 独有能力：上游把建号收敛到 Social / 设备码
 * 与 KAM 导入后，API Key 凭据没有 OAuth 流程可走，这里单独保留一个粘贴入口。
 */
export function KiroLoginChoiceDialog({
  open,
  onOpenChange,
  onChooseSocial,
  onChooseDevice,
  onChooseApiKey,
}: KiroLoginChoiceDialogProps) {
  const { t } = useTranslation()
  const focusProps = useDialogReturnFocus()

  const options = [
    {
      key: 'social',
      icon: UserRoundPlus,
      title: t('credentials.kiroLoginSocialTitle'),
      desc: t('credentials.kiroLoginSocialDesc'),
      onSelect: onChooseSocial,
    },
    {
      key: 'device',
      icon: KeyRound,
      title: t('credentials.kiroLoginDeviceTitle'),
      desc: t('credentials.kiroLoginDeviceDesc'),
      onSelect: onChooseDevice,
    },
    {
      key: 'api_key',
      icon: ShieldCheck,
      title: t('credentials.kiroApiKeyMenuItem'),
      desc: t('credentials.kiroApiKeyMenuItemDesc'),
      onSelect: onChooseApiKey,
    },
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg" {...focusProps}>
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="grid size-[34px] shrink-0 place-items-center rounded-[9px] bg-brand-soft text-brand">
              <UserRoundPlus className="size-4" aria-hidden="true" />
            </span>
            <DialogTitle>{t('credentials.kiroLoginChoiceTitle')}</DialogTitle>
          </div>
          <DialogDescription>{t('credentials.kiroLoginChoiceDesc')}</DialogDescription>
        </DialogHeader>

        <div className="space-y-2">
          {options.map(({ key, icon: Icon, title, desc, onSelect }) => (
            <button
              key={key}
              type="button"
              onClick={onSelect}
              className="flex w-full items-center gap-3 rounded-[9px] border-[0.5px] border-hairline bg-surface-2/40 px-3 py-2.5 text-left transition-colors hover:bg-surface-3 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand"
            >
              <span className="grid size-8 flex-none place-items-center rounded-[8px] bg-brand-soft text-brand">
                <Icon className="size-[15px]" aria-hidden="true" />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-[12.5px] font-semibold text-ink">{title}</span>
                <span className="block truncate text-[11px] text-ink-3">{desc}</span>
              </span>
              <ChevronRight className="size-4 flex-none text-ink-3" aria-hidden="true" />
            </button>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}

type Props = {
  relPath: string;
  kind: string;
  onForce: () => void;
  onClose: () => void;
};

/** 二进制/图片/文档文件默认不读取正文；只有用户明确点击“强制显示”才尝试文本预览。 */
export function UnsupportedPreviewModal({ relPath, kind, onForce, onClose }: Props) {
  return (
    <div className="preview-modal" role="dialog" aria-modal="true" aria-label={`不支持直接预览 ${relPath}`}>
      <div className="preview-modal__panel">
        <header className="preview-modal__header">
          <strong className="preview-modal__path">{relPath}</strong>
          <div className="preview-modal__actions">
            <button type="button" className="kb-action" onClick={onClose}>关闭</button>
          </div>
        </header>
        <p className="muted">
          该文件类型（{kind}）不是可直接文本预览的格式，默认不读取正文以避免显示乱码或二进制内容。
          如需查看，可使用“强制显示”（可能显示乱码），或用系统应用打开。
        </p>
        <div className="preview-modal__actions">
          <button type="button" className="kb-action" onClick={onForce}>强制显示</button>
        </div>
      </div>
    </div>
  );
}

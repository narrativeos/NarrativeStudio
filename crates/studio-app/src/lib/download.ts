/**
 * 浏览器里的「保存」。
 *
 * 桌面端的保存走文件对话框 + 后端写盘；Web 面没有那条路——保存就是
 * 浏览器的下载：Blob + 锚点。文件名与桌面端对话框的缺省名同一套，
 * 用户拿到的文件一模一样。
 */

export function triggerDownload(filename: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  // 微任务后释放：click 是同步派发，但 blob 的读取可能在下一拍。
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function downloadText(
  filename: string,
  text: string,
  mime: string,
): void {
  triggerDownload(filename, new Blob([text], { type: `${mime};charset=utf-8` }));
}
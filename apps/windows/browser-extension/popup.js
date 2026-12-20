chrome.runtime.sendMessage({ action: 'status' }).then(({ connected, error }) => {
  const badge = document.getElementById('badge');
  badge.textContent = connected ? '已连接' : '正在重连';
  badge.classList.toggle('live', connected);
  document.getElementById('issue').textContent = error;
});

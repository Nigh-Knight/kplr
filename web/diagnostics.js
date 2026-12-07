export function diagnosticSummary(data) {
  const files=Array.isArray(data.files)?data.files:[];
  const jobs=Array.isArray(data.jobs)?data.jobs:[];
  const count=health=>files.filter(file=>file.health===health).length;
  const lines=[
    `Library check: ${new Date(data.generated_at_ms).toLocaleString()}`,
    `${files.length} recorded files`,
    `${count('unrecoverable')} unavailable at the last check`,
    `${count('degraded')} recoverable with reduced protection at the last check`,
    `${files.filter(file=>!file.verified_at_ms).length} not yet verified`,
    `${jobs.filter(job=>job.state==='failed').length} failed operations`,
    'These are recorded observations, not a prediction of future data loss.',
  ];
  if(data.checkpoint_at_ms)lines.push(`Library index copy checked: ${new Date(data.checkpoint_at_ms).toLocaleString()} (same account, not independent protection).`);
  else lines.push('No library index recovery-copy evidence is recorded.');
  return lines.join('\n');
}

type Call = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
const WRITES = new Set(["save_edl", "undo_edl", "redo_edl"]);

/**
 * As gravações da timeline rodam fora da thread da janela. Enquanto uma está pendente, todo comando
 * espera por ela: exportar, trocar de projeto ou editar de novo nunca encontram o arquivo antigo.
 */
export function ordered(raw: Call): Call {
  let pending: Promise<unknown> | undefined;
  return <T>(cmd: string, args?: Record<string, unknown>) => {
    const run = () => raw<T>(cmd, args);
    const job = pending ? pending.then(run, run) : run();
    if (WRITES.has(cmd)) {
      const write: Promise<unknown> = job.catch(() => {}).then(() => { if (pending === write) pending = undefined; });
      pending = write;
    }
    return job;
  };
}

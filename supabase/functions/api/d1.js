// Imita a interface do D1 (prepare/bind/first/all/run/batch) sobre Postgres.
export function d1(query, transaction) {
  const pg = (sql) => {
    let n = 0;
    return sql.replace(/\?(\d*)/g, (_, i) => `$${i || ++n}`);
  };
  const clean = (args) => args.map((a) => (a === undefined || Number.isNaN(a) ? null : a));
  const statement = (sql, args = []) => {
    const exec = (q = query) => q(pg(sql), clean(args));
    return {
      exec,
      bind: (...a) => statement(sql, a),
      first: async () => (await exec()).rows[0] ?? null,
      all: async () => ({ results: (await exec()).rows }),
      run: async () => ({ meta: { changes: (await exec()).count } }),
    };
  };
  return {
    prepare: (sql) => statement(sql),
    batch: (list) => transaction(async (q) => {
      for (const s of list) await s.exec(q);
    }),
  };
}

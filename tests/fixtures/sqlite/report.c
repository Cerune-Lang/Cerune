/* Exercise the public ABI with no compiler-owned C types. The host rejects
   a materialized row, observes the rollback twice, then reuses the connection. */
#include "cerune_db_v1.h"
#include <stdio.h>
#include <string.h>

static uint32_t read_row(void *user, size_t index, const cerune_db_row_v1 *rows, size_t count) {
    if (index != 0 || count != 1 || rows[0].count != 1 || rows[0].cells[0].tag != 1 ||
        rows[0].cells[0].integer != 3) return 99;
    return *(const uint32_t *)user;
}
static void print_report(void *unused, cerune_db_bytes_v1 bytes) {
    (void)unused;
    fwrite(bytes.data, 1, bytes.length, stdout);
    fputc('\n',stdout);
}
int main(void) {
    uint8_t json[65537];
    size_t length=fread(json,1,sizeof(json),stdin);
    cerune_db_context_v1 *db=NULL;
    if (ferror(stdin) || cerune_db_v1_open((cerune_db_bytes_v1){json,length},&db)) return 1;
    static const uint8_t text[]="UPDATE t SET n = n + ?1 RETURNING n";
    cerune_db_cell_v1 delta={1,2,0,{NULL,0}};
    cerune_db_statement_v1 update={{text,sizeof(text)-1},{&delta,1}};
    cerune_db_origin_v1 origin={17,2,40,60};
    uint32_t status=2;
    cerune_db_outcome_v1 out;
    if (cerune_db_v1_run(db,&update,1,0,origin,&status,read_row,&out) ||
        out.transaction!=2 || !out.failure.present) return 2;
    for (unsigned i=0;i<2;++i)
        if (cerune_db_v1_report(db,NULL,print_report)) return 3;
    status=0;
    if (cerune_db_v1_run(db,&update,1,0,origin,&status,read_row,&out) ||
        out.transaction!=1 || out.failure.present) return 4;
    cerune_db_v1_close(db);
    return 0;
}

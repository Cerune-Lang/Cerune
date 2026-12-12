
/* Convert each statement's rows while the host still holds its transaction. */
typedef struct {
    size_t requested, completed;
    @RESULT@ *prepared;
    cerune_dynamic_array results;
    const char *failure;
} cerune_db_results_@ID@;

static const char *cerune_db_finish_@ID@(cerune_db_results_@ID@ *state) {
    const char *code = cerune_array_try_allocate((int64_t)state->completed, @RESULT_WIDTH@, sizeof(@RESULT@), &state->results);
    if (!code && state->completed) {
        memcpy(state->results.owner->data, state->prepared, state->completed * sizeof(@RESULT@));
        state->results.owner->initialized = (int64_t)state->completed;
    }
    return code;
}

static uint32_t cerune_db_rows_@ID@(void *user, size_t index, const cerune_db_row_v1 *rows, size_t count) {
    cerune_db_results_@ID@ *state = user;
    @RESULT@ *statement = &state->prepared[index];
    const char *code = cerune_array_try_allocate((int64_t)count, @ROW_WIDTH@, sizeof(@ROW@), &statement->cerune_field_rows);
    for (size_t j=0; !code && j<count; ++j) {
        @ROW@ *row = &((@ROW@ *)statement->cerune_field_rows.owner->data)[j];
        code = cerune_array_try_allocate((int64_t)rows[j].count, @VALUE_WIDTH@, sizeof(@VALUE@), &row->cerune_field_cells);
        for (size_t k=0; !code && k<rows[j].count; ++k) {
            cerune_db_cell_v1 cell = rows[j].cells[k];
            @VALUE@ *v = &((@VALUE@ *)row->cerune_field_cells.owner->data)[k];
            *v = (@VALUE@){0};
            v->@TAG@ = cell.tag;
            v->@INT@ = cell.integer;
            v->@REAL@ = cell.real;
            code = cerune_string_try_from_bytes(cell.bytes.data, cell.tag==3 ? (int64_t)cell.bytes.length : 0, &v->@TEXT@);
            if (!code && cell.tag==4) {
                code = cerune_array_try_allocate((int64_t)cell.bytes.length, 8, sizeof(uint64_t), &v->@BLOB@);
                if (!code && cell.bytes.length) {
                    for (size_t b=0; b<cell.bytes.length; ++b) ((uint64_t *)v->@BLOB@.owner->data)[b]=cell.bytes.data[b];
                    v->@BLOB@.owner->initialized = (int64_t)cell.bytes.length;
                }
            }
            if (!code) ++row->cerune_field_cells.owner->initialized;
        }
        if (!code) ++statement->cerune_field_rows.owner->initialized;
    }
    if (!code && ++state->completed == state->requested) code=cerune_db_finish_@ID@(state);
    state->failure=code;
    return !code ? 0 : !strcmp(code,"allocation-failed") ? 2 : 1;
}

static @FAILURE@ cerune_db_failure_@ID@(cerune_db_failure_v1 f) {
    @FAILURE@ value = {0};
    value.cerune_field_present = f.present != 0;
    value.cerune_field_phase = (cerune_string){f.phase.data,f.phase.length};
    value.cerune_field_reason = (cerune_string){f.reason.data,f.reason.length};
    value.cerune_field_denied = (cerune_string){f.denied.data,f.denied.length};
    value.cerune_field_statement_index = f.statement;
    value.cerune_field_sqlite_code = f.sqlite_code;
    return value;
}
static @OUT@ cerune_db_run_@ID@(@REQ@ request, const cerune_db_site *site) {
    if (!cerune_database) {
        fflush(stdout);
        fprintf(stderr, "cerune: db.run requires an explicit database connection%s", site->text);
        exit(1);
    }
    size_t count = (size_t)cerune_array_length(request.cerune_field_statements);
    cerune_db_statement_v1 *input = count ? calloc(count,sizeof(*input)) : NULL;
    cerune_db_results_@ID@ state = {0};
    state.requested=count;
    state.prepared = count ? calloc(count,sizeof(*state.prepared)) : NULL;
    if (count && (!input || !state.prepared)) cerune_runtime_fail("allocation-failed",site->text);
    for (size_t i=0; i<count; ++i) {
        @STMT@ *stmt=&((@STMT@ *)request.cerune_field_statements.owner->data)[i];
        cerune_string sql=stmt->cerune_field_sql;
        input[i].sql=(cerune_db_bytes_v1){sql.data,sql.length};
        size_t n=(size_t)cerune_array_length(stmt->cerune_field_parameters);
        cerune_db_cell_v1 *cells=n ? calloc(n,sizeof(*cells)) : NULL;
        if (n && !cells) cerune_runtime_fail("allocation-failed",site->text);
        input[i].parameters=(cerune_db_row_v1){cells,n};
        for (size_t j=0; j<n; ++j) {
            @VALUE@ *v=&((@VALUE@ *)stmt->cerune_field_parameters.owner->data)[j];
            cells[j].tag=(uint32_t)v->@TAG@;
            cells[j].integer=v->@INT@;
            cells[j].real=v->@REAL@;
            if (cells[j].tag==3) cells[j].bytes=(cerune_db_bytes_v1){v->@TEXT@.data,v->@TEXT@.length};
            if (cells[j].tag==4 && cerune_array_length(v->@BLOB@)) {
                size_t len=(size_t)cerune_array_length(v->@BLOB@);
                uint8_t *buf=malloc(len);
                if (!buf) cerune_runtime_fail("allocation-failed",site->text);
                for (size_t b=0;b<len;++b) buf[b]=(uint8_t)((uint64_t *)v->@BLOB@.owner->data)[b];
                cells[j].bytes=(cerune_db_bytes_v1){buf,len};
            }
        }
    }
    cerune_db_outcome_v1 outcome;
    uint32_t status=cerune_db_v1_run(cerune_database,input,count,(uint32_t)request.cerune_field_finish.@TAG@,
        site->numeric,&state,cerune_db_rows_@ID@,&outcome);
    for (size_t i=0;i<count;++i) {
        const cerune_db_cell_v1 *cells=input[i].parameters.cells;
        for (size_t j=0;j<input[i].parameters.count;++j) if(cells[j].tag==4) free((void *)cells[j].bytes.data);
        free((void *)cells);
    }
    free(input);
    if (status) cerune_runtime_fail(status==2 ? "allocation-failed" : "invalid-database-operation",site->text);
@TRACE@    if (!state.failure && state.completed<count) state.failure=cerune_db_finish_@ID@(&state);
    free(state.prepared);
    if (state.failure) cerune_runtime_fail(state.failure,site->text);
    @OUT@ result={0};
    result.cerune_field_transaction.@TAG@=outcome.transaction;
    result.cerune_field_results=state.results;
    result.cerune_field_failure=cerune_db_failure_@ID@(outcome.failure);
    result.cerune_field_rollback_failure=cerune_db_failure_@ID@(outcome.rollback_failure);
    return result;
}

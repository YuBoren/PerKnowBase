-- 0.1.7 / W4 验收续修：历史保存总结/测试模式的完整快照（可空，旧记录保持 NULL）。
-- 同时把旧版 DOCX 文件标记为 stale，使 native-2 重解析后页级定位替换旧逻辑行号。
ALTER TABLE history ADD COLUMN summary_json TEXT;
ALTER TABLE history ADD COLUMN prompt_json TEXT;

UPDATE file_node
   SET parse_status = 'pending', index_status = 'stale'
 WHERE kind = 'docx'
   AND parse_status = 'parsed'
   AND index_status = 'indexed';

-- 0.1.3 / DEC-20261206-31：文件节点显式区分目录。
-- 旧库按 W2 的目录节点约定回填（dir_node 在 0.1.3 之前的形态）；
-- 新写入由 FileNode.is_dir 决定，不再依赖 parse_status/ext 的启发式。
ALTER TABLE file_node ADD COLUMN is_dir INTEGER NOT NULL DEFAULT 0;

UPDATE file_node
   SET is_dir = 1
 WHERE kind = 'other'
   AND ext IS NULL
   AND content_hash IS NULL
   AND size = 0
   AND parse_status = 'skipped';

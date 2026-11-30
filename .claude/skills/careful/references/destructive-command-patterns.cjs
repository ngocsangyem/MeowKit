'use strict';
// destructive-command-patterns.cjs — the table of commands worth a confirmation.
//
// Order is significant: the first match wins, so a narrower rule must come
// before the broader one it is a special case of. Namespace deletion sits ahead
// of generic resource deletion for exactly that reason.
//
// Severity classifies the damage, not the response: CRITICAL means irreversible
// or whole-system, HIGH means expensive to undo. The guard decides what to do
// with that, and only escalates to a refusal in a production context.

/** Build outputs and dependency trees — deleting these is routine, not destructive. */
const DISPOSABLE_TARGETS = [
  'node_modules', '.next', 'dist', '__pycache__', '.cache', 'build',
  '.turbo', 'coverage', '.gradle', 'target', 'vendor', 'Pods', '.venv', 'venv',
];

/** `[pattern, warning, id, severity, lowercase]` — lowercase for prose-like syntax. */
const PATTERNS = [
  [/\brm\s+(-[a-zA-Z]*[rR]|--recursive)/, 'Destructive: recursive delete (rm -r). This permanently removes files.', 'rm_recursive', 'CRITICAL', false],
  [/find\s+.*-delete\b/, 'Destructive: find -delete removes matched files. Run with -print first to review.', 'find_delete', 'HIGH', false],
  [/find\s+.*-exec\s+rm\b/, 'Destructive: find -exec rm mass-deletes files. Run with -print first to review.', 'find_exec_rm', 'HIGH', false],
  [/\b(shred|wipe)\s+/, 'Destructive: shred/wipe irreversibly overwrites files.', 'shred_wipe', 'CRITICAL', false],
  [/\bdd\s+.*of=\/dev\/(sd|disk|nvme)/, 'Destructive: dd with disk target overwrites raw disk. Can destroy the machine.', 'dd_disk', 'CRITICAL', false],
  [/chmod\s+(-R\s+|--recursive\s+)(000|777)\b/, 'Destructive: recursive chmod 000/777 corrupts permissions. Apply to specific paths instead.', 'chmod_recursive_dangerous', 'HIGH', false],

  [/drop\s+(table|database|schema)/, 'Destructive: SQL DROP detected. This permanently deletes database objects.', 'sql_drop', 'CRITICAL', true],
  [/\btruncate\b/, 'Destructive: SQL TRUNCATE deletes all rows from a table.', 'sql_truncate', 'CRITICAL', true],
  [/prisma\s+migrate\s+reset\b/, 'Destructive: prisma migrate reset drops and recreates the database.', 'prisma_reset', 'CRITICAL', false],
  [/(rails|rake|bundle\s+exec\s+rake)\s+db:drop\b/, 'Destructive: db:drop wipes the Rails database.', 'rails_db_drop', 'CRITICAL', false],
  [/flyway\s+clean\b/, 'Destructive: flyway clean drops all DB objects managed by Flyway.', 'flyway_clean', 'CRITICAL', false],

  [/redis-cli\s+.*\b(flushall|flushdb)\b/, 'Destructive: Redis FLUSH wipes keys. FLUSHALL hits all DBs; FLUSHDB hits current.', 'redis_flush', 'CRITICAL', true],
  [/(mongo|mongosh).*dropDatabase\(/, 'Destructive: MongoDB dropDatabase removes the entire database.', 'mongo_drop_db', 'CRITICAL', false],

  [/git\s+push\s+.*(?:-f\b|--force\b(?!-with-lease\b)|(?:^|\s)\+[^\s]+)/, 'Destructive: git force-push rewrites remote history. Prefer --force-with-lease.', 'git_force_push', 'CRITICAL', false],
  [/git\s+push\s+.*(?:--delete|-d)(?=$|[\s;&|()<>'"])/, 'Destructive: git push --delete removes a remote ref.', 'git_push_delete', 'HIGH', false],
  [/git\s+branch\s+.*-D(?=$|[\s;&|()<>'"])/, 'Destructive: git branch -D removes a branch even if unmerged.', 'git_branch_delete', 'HIGH', false],
  [/git\s+reset\s+--hard/, 'Destructive: git reset --hard discards all uncommitted changes. Stash first.', 'git_reset_hard', 'HIGH', false],
  [/git\s+(checkout|restore)\s+(?:--\s+)?\./, 'Destructive: discards all uncommitted changes in the working tree. git diff first.', 'git_discard', 'HIGH', false],
  [/git\s+clean\s+(-[a-zA-Z]*f[a-zA-Z]*d|-f\s+-d)/, 'Destructive: git clean -fd/-fdx deletes untracked files. Use -n for dry run first.', 'git_clean_force', 'HIGH', false],
  [/git\s+filter-(branch|repo)\b/, 'Destructive: git filter-branch/filter-repo rewrites entire history. Backup branch first.', 'git_filter', 'CRITICAL', false],

  [/kubectl\s+delete\s+(namespace|ns)\b/, 'Destructive: kubectl delete namespace removes the entire namespace and all its resources.', 'kubectl_delete_ns', 'CRITICAL', false],
  [/kubectl\s+delete\b/, 'Destructive: kubectl delete removes Kubernetes resources. Describe first to understand dependencies.', 'kubectl_delete', 'HIGH', false],
  [/docker\s+(rm\s+.*-f|system\s+prune\s+.*-a)/, 'Destructive: docker force-remove or prune -a. Removes containers/images/volumes.', 'docker_destructive', 'HIGH', false],
  [/docker\s+volume\s+rm\b/, 'Destructive: docker volume rm removes stored volume data.', 'docker_volume_rm', 'HIGH', false],
  [/helm\s+uninstall\b/, 'Destructive: helm uninstall tears down the release. Run \'helm get all <release>\' first.', 'helm_uninstall', 'HIGH', false],

  [/terraform\s+destroy\b/, 'Destructive: terraform destroy removes all managed infrastructure. Run \'terraform plan -destroy\' first.', 'terraform_destroy', 'CRITICAL', false],
  [/aws\s+s3\s+rm\s+.*(--recursive|-r\b)/, 'Destructive: aws s3 rm --recursive wipes bucket contents. Enable versioning first.', 'aws_s3_rm_recursive', 'CRITICAL', false],
  [/gcloud\s+.*\bdelete\b/, 'Destructive: gcloud delete removes a cloud resource. Check dependencies via console first.', 'gcloud_delete', 'HIGH', false],
];

/**
 * True when a recursive delete names only disposable targets. Without this a
 * routine `rm -rf node_modules` would prompt every time, which trains people to
 * approve the prompt without reading it.
 */
function isDisposableCleanup(command) {
  // Allow only a single, literal rm invocation with local, named targets.
  const words = command.trim().split(/\s+/);
  if (words.shift() !== 'rm') return false;
  const options = [];
  while (words[0] && /^-[a-zA-Z]+$|^--recursive$|^--force$/.test(words[0])) options.push(words.shift());
  if (!options.some((option) => option === '--recursive' || /^-[a-zA-Z]*[rR]/.test(option))) return false;
  return words.length > 0 && words.every((target) => {
    const local = target.replace(/^\.\//, '').replace(/\/+$/, '');
    return DISPOSABLE_TARGETS.includes(local);
  });
}

/** The most severe matching rule, or null. */
function classify(command) {
  const lower = command.toLowerCase();
  // These simple commands treat their arguments as text, not SQL. Only skip
  // them when no shell operators can hide another command.
  const inertText = !/[;&|\n`$<>]/.test(command) && /^\s*(?:git\s+commit\b|grep\b|truncate\s+-)/.test(command);
  let finding = null;
  for (const [pattern, warning, id, severity, useLower] of PATTERNS) {
    if (inertText && (id === 'sql_drop' || id === 'sql_truncate')) continue;
    if (pattern.test(useLower ? lower : command)) {
      if (!finding || (severity === 'CRITICAL' && finding.severity !== 'CRITICAL')) {
        finding = { warning, id, severity };
      }
    }
  }
  return finding;
}

module.exports = { DISPOSABLE_TARGETS, PATTERNS, classify, isDisposableCleanup };

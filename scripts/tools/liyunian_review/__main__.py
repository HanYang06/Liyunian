"""允许 `python -m tools.liyunian_review` 直接运行命令行。"""

from tools.liyunian_review.cli import main

if __name__ == "__main__":
    raise SystemExit(main())

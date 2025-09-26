use clap::Parser;
use fantoccini::{ClientBuilder, Locator};
use log::{debug, error, info, warn};
use reqwest::Url;
use rustls::crypto::CryptoProvider;
use rustls::crypto::ring::default_provider;
use serde_json::json;
use std::path::Path;

/// 一个简单的 HTML form 抓取器
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// 从文件读取 URL 列表（每行一个）
    #[arg(long)]
    url_file: Option<String>,

    /// 直接指定单个 URL
    #[arg(long)]
    url: Option<String>,

    /// 存放结果 HTML 文件的目录
    #[arg(long, default_value = ".")]
    output_dir: Option<String>,

    /// chrome 二进制路径
    #[arg(long, default_value = "/usr/bin/chrome")]
    chrome_binary: Option<String>,

    /// webdriver 监听端口
    #[arg(long, short, default_value = "9515")]
    webdriver_port: Option<u16>,
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    let args = Args::parse();

    // 至少要指定一个参数
    if args.url_file.is_none() && args.url.is_none() {
        error!("必须使用 --url-file 或 --url 指定目标");
        std::process::exit(1);
    }

    if args.output_dir.is_some() {
        let dir = &args.output_dir.clone().unwrap();
        let dir = Path::new(dir);
        if !dir.exists() {
            error!("output dir `{}` not exists.", &dir.display());
            std::process::exit(1);
        }
    }

    // 构造待抓取的 URL 列表
    let mut urls: Vec<String> = Vec::new();

    if let Some(path) = args.url_file
        && Path::new(path.as_str()).exists()
        && Path::new(path.as_str()).is_file()
    {
        if let Ok(content) = std::fs::read_to_string(path) {
            for line in content.lines() {
                debug!("line: `{line}`");
                let url = line.trim().to_string();
                if !url.is_empty() {
                    urls.push(url);
                }
            }
        }
    }

    if let Some(u) = args.url {
        urls.push(u);
    }

    info!("urls: {urls:?}");

    // Chrome capabilities
    let caps = json!({
        "browserName": "chrome",
        "goog:chromeOptions": {
            "binary": format!("{}", args.chrome_binary.unwrap()),
            "args": ["--disable-gpu", "--no-sandbox", "--ignore-certificate-errors"]
        }
    });

    let _ = CryptoProvider::install_default(default_provider());
    // 启动 WebDriver（需提前安装 chromedriver 或使用内置服务）
    let webdriver = format!("http://localhost:{}", args.webdriver_port.unwrap());
    let client = ClientBuilder::rustls()?
        .capabilities(caps.as_object().unwrap().clone())
        .connect(&webdriver)
        .await?;

    // 遍历抓取
    for url in urls {
        println!("Fetching {}", url);

        client.goto(&url).await?;

        // 等待动态内容加载（例如等待某个元素出现）
        if let Ok(_) = client.wait().for_element(Locator::Css("form")).await {
            // 获取渲染后的 HTML
            let html = client.source().await?;
            debug!("渲染后的内容: {}", html);

            let title = client.title().await?;
            info!("Page title: `{}`", title.trim());

            let output_filename = if let Ok(title) = client.title().await
                && !title.trim().is_empty()
            {
                title.trim().to_ascii_lowercase()
            } else {
                warn!("Page title is empty, use host as title");
                if let Ok(url) = client.current_url().await
                    && url.has_host()
                    && url.host_str().is_some_and(|host| !host.trim().is_empty())
                {
                    url.host_str().unwrap().trim().to_ascii_lowercase()
                } else {
                    let url = Url::parse(&url).unwrap();
                    url.host_str().unwrap().trim().to_ascii_lowercase()
                }
            };

            let host = Url::parse(&url)
                .unwrap()
                .host_str()
                .unwrap()
                .trim()
                .to_ascii_lowercase();
            let output_filename = format!("{}-{}.html", &host, &output_filename);
            let output_filename =
                Path::new(&args.output_dir.clone().unwrap()).join(&output_filename);
            info!("output filename: {:?}", &output_filename);
            std::fs::write(output_filename.to_str().unwrap(), html.as_bytes())?;
        }
    }

    // 关闭浏览器
    client.close().await?;

    Ok(())
}

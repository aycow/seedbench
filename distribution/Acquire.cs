// SPDX-License-Identifier: Apache-2.0
// Built with the Windows .NET Framework compiler. No third-party installer plug-ins.
using System;
using System.IO;
using System.IO.Compression;
using System.Collections.Generic;
using System.Drawing;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading;
using System.Windows.Forms;

sealed class Acquire : Form {
    readonly string root, cache;
    readonly bool quiet, offline;
    readonly ProgressBar progress = new ProgressBar();
    readonly Label state = new Label();
    readonly Button cancel = new Button();
    volatile bool stop;
    volatile HttpWebRequest pending;
    int result=1;
    readonly List<string[]> inputs=new List<string[]>(), files=new List<string[]>();
    Acquire(string[] args) {
        root=Path.GetFullPath(args[0]);
        cache=Path.GetFullPath(args[1]);
        quiet=Array.IndexOf(args,"quiet")>=0;
        offline=Array.IndexOf(args,"offline")>=0;
        using(var r=new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("Plan"))) {
            string line;
            while((line=r.ReadLine())!=null) {
                var v=line.Split('\t');
                if(v[0]=="archive") inputs.Add(v); else files.Add(v);
            }
        }
        if(quiet)return;
        Text="SeedBench Setup";Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font=new Font("Segoe UI",10);BackColor=Color.FromArgb(16,24,29);ForeColor=Color.White;
        FormBorderStyle=FormBorderStyle.FixedDialog; MaximizeBox=false;MinimizeBox=false;
        StartPosition=FormStartPosition.CenterScreen;ClientSize=new Size(510,202);
        var title=new Label {Text="Preparing SeedBench", Font=new Font("Segoe UI",16,FontStyle.Bold),
            ForeColor=Color.FromArgb(88,225,201),AutoSize=true,Left=20,Top=14};
        state.SetBounds(24,60,462,45);progress.SetBounds(24,110,462,13);
        cancel.Text="Cancel";cancel.SetBounds(380,145,106,36);cancel.FlatStyle=FlatStyle.Flat;
        cancel.Click+=(s,e)=>Stop();
        Controls.AddRange(new Control[]{title,state,progress,cancel});
        FormClosing+=(s,e)=>{if(!finished){e.Cancel=true;Stop();}};
        Shown+=(s,e)=>{new Thread(Run){IsBackground=true}.Start();};
    }
    // Private opt-in diagnostic. Create only, fixed fields, never record user paths or URLs.
    StreamWriter log;
    void Record(string phase, string[] row=null) {
        try {
            if(log==null) return;
            long ms=(DateTime.UtcNow.Ticks-621355968000000000L)/10000;
            log.WriteLine(ms+"\t"+phase+"\t"+(row==null?"\t\t":row[1]+"\t"+row[3]+"\t"+row[4]));
            log.Flush();
        }catch(IOException){}
    }
    bool finished;
    void Stop(){stop=true;cancel.Enabled=false;state.Text="Cancelling…";var r=pending;if(r!=null)r.Abort();}
    void Check(){if(stop)throw new OperationCanceledException();}
    void Report(string text,long done,long total){
        Check();
        if(!quiet) BeginInvoke(new Action(()=>{state.Text=text;progress.Value=(int)(100*done/Math.Max(1,total));}));
    }
    void Run(){
        string path=Environment.GetEnvironmentVariable("SEEDBENCH_SETUP_LOG");
        if(!String.IsNullOrEmpty(path)){
            try {
                if(Path.IsPathRooted(path))
                    log=new StreamWriter(new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.Read));
            }catch(Exception){}
        }
        try{Prepare();Check();result=0;Record("ready");}
        catch(Exception e){
            result=stop?2:1;
            Record(stop?"cancelled":"failed");
            if(quiet) Console.Error.WriteLine(e.Message);
            if(!quiet&&!stop)Invoke(new Action(()=>MessageBox.Show(this,
                e.Message+"\n\nCheck free space and connectivity. If using local archives, replace damaged files with the pinned originals. Run setup again.",
                "Setup could not complete",MessageBoxButtons.OK,MessageBoxIcon.Warning)));
        }
        if(log!=null)try {log.Dispose();}catch(IOException){}
        if(!quiet)BeginInvoke(new Action(()=>{finished=true;Close();}));
    }
    static void Require(bool value,string why){if(!value)throw new InvalidDataException(why);}
    static bool Allowed(Uri uri) {
        if(uri.Scheme!="https" || !uri.IsDefaultPort || uri.UserInfo!="")return false;
        switch(uri.IdnHost.ToLowerInvariant()){
            case "github.com": case "release-assets.githubusercontent.com":
            case "objects.githubusercontent.com": case "www.python.org":
            case "files.pythonhosted.org":return true;
            default:return false;
        }
    }
    void CopyBounded(Stream src,Stream dst,long expected,string label){
        var buffer=new byte[131072];long count=0;int n;long next=0;
        while((n=src.Read(buffer,0,buffer.Length))!=0) {
            Check();count+=n;Require(count<=expected,"Unexpected data beyond the pinned length.");
            dst.Write(buffer,0,n);
            if(label!=null && count>=next){
                Report(label+"  "+(count/1048576.0).ToString("F1")+" / "+(expected/1048576.0).ToString("F1")+" MiB",count,expected);
                next=count+524288;
            }
        }
        Require(count==expected,"Incomplete file. The transfer stopped early.");
    }
    void Download(string[] row, Stream dst){
        Uri uri=new Uri(row[2]);long length=long.Parse(row[3]);
        for(int i=0;i<6;i++){
            Check();Require(Allowed(uri),"Unexpected download destination.");
            var r=(HttpWebRequest)WebRequest.Create(uri);
            r.AllowAutoRedirect=false;r.Timeout=45000;r.ReadWriteTimeout=45000;
            r.UserAgent="SeedBench-Setup/0.1.34";pending=r;
            using(var response=(HttpWebResponse)r.GetResponse()){
                if((int)response.StatusCode>=300&&(int)response.StatusCode<400){
                    uri=new Uri(uri,response.Headers["Location"]);continue;
                }
                Require(response.StatusCode==HttpStatusCode.OK &&
                    (response.ContentLength==-1 || response.ContentLength==length),"Unexpected server response or package length.");
                using(var stream=response.GetResponseStream())CopyBounded(stream,dst,length,"Downloading "+row[5]);
                pending=null;return;
            }
        }
        throw new IOException("Too many redirects.");
    }
    static string Digest(Stream s){
        using(var h=SHA256.Create())return BitConverter.ToString(h.ComputeHash(s)).Replace("-","").ToLowerInvariant();
    }
    string Target(string rel) {
        var path=Path.GetFullPath(Path.Combine(root,rel.Replace('/',Path.DirectorySeparatorChar)));
        Require(path.StartsWith(root+"\\",StringComparison.OrdinalIgnoreCase),"Invalid file destination.");
        return path;
    }
    static void SafeFolder(string folder){
        for(var dir=new DirectoryInfo(folder);dir!=null;dir=dir.Parent)
            if(dir.Exists)Require((dir.Attributes&FileAttributes.ReparsePoint)==0,"Use a local folder without links or junctions.");
    }
    void Prepare(){
        ServicePointManager.SecurityProtocol=SecurityProtocolType.Tls12;
        ServicePointManager.CheckCertificateRevocationList=true;
        SafeFolder(root);
        Require(Directory.Exists(root),"Missing staging directory.");
        long need=0;
        foreach(var item in files)if(item[0]!="core")need+=long.Parse(item[3]);
        Require(new DriveInfo(Path.GetPathRoot(root)).AvailableFreeSpace>=need+150L*1048576,"Insufficient free space for runtime staging.");
        foreach(var pkg in inputs){
            string file=Path.Combine(cache,pkg[1]);
            bool local=File.Exists(file);
            if(!local && offline)throw new FileNotFoundException("Local archive missing: "+pkg[1]);
            Record(local?"cache":"download",pkg);
            Report((local?"Reading ":"Connecting for ")+pkg[5],0,1);
            using(var stream=local?File.Open(file,FileMode.Open,FileAccess.Read,FileShare.Read):
                new FileStream(Path.Combine(root,Guid.NewGuid().ToString("N")+".part"),FileMode.CreateNew,FileAccess.ReadWrite,FileShare.None,131072,FileOptions.DeleteOnClose)){
                if(!local){
                    for(int attempt=1;;attempt++) {
                        try{Download(pkg,stream);break;}
                        catch(WebException){
                            Check();if(attempt>=2)throw;
                            Record("retry",pkg);Report("Retrying "+pkg[5],0,1);
                            stream.Position=0;stream.SetLength(0);
                        }finally{pending=null;}
                    }
                    stream.Position=0;
                }
                Report("Verifying SHA-256 for "+pkg[5],0,1);
                Require(stream.Length==long.Parse(pkg[3])&&Digest(stream)==pkg[4],"Integrity check failed for "+pkg[5]+".");
                Record("verified",pkg);
                stream.Position=0;
                using(var zip=new ZipArchive(stream,ZipArchiveMode.Read,true)){
                    var list=files.FindAll(q=>q[0]==pkg[1]);
                    int count=0;
                    foreach(var row in list){
                        Check();
                        string dst=Target(row[2]);
                        var member=zip.GetEntry(row[1]);
                        Require(member!=null&&member.Length==long.Parse(row[3]),"Missing or incompatible archive member.");
                        SafeFolder(Path.GetDirectoryName(dst));Directory.CreateDirectory(Path.GetDirectoryName(dst));
                        using(var src=member.Open())using(var output=new FileStream(dst,FileMode.CreateNew,FileAccess.Write,FileShare.None))
                            CopyBounded(src,output,member.Length,null);
                        if(++count%12==1||count==list.Count)Report("Installing "+pkg[5]+"  "+count+" / "+list.Count,count,list.Count);
                    }
                }
            }
            Record("extracted",pkg);
        }
        int done=0;
        foreach(var row in files){
            Check();
            using(var f=File.OpenRead(Target(row[2])))Require(f.Length==long.Parse(row[3])&&Digest(f)==row[4],"Final verification failed for "+row[2]);
            if(++done%15==1||done==files.Count)Report("Finalizing and verifying files  "+done+" / "+files.Count,done,files.Count);
        }
    }
    // Reinstallation after an upgrade can leave a historical guide. Preserve it.
    static bool OnlyHistoricalGuides(string path) {
        string dir=Path.GetFullPath(path);
        SafeFolder(dir);
        foreach(var entry in new DirectoryInfo(dir).EnumerateFileSystemInfos()) {
            if((entry.Attributes & (FileAttributes.Directory|FileAttributes.ReparsePoint))!=0)return false;
            string expected; long expectedBytes;
            switch(entry.Name) {
                case "Start-M30.md":expectedBytes=2386;expected="e7139fc40fc13f49ad38beaa92af296ae62dc4cf20372e2893998ad77d6b013d";break;
                case "Start-M32.md":expectedBytes=3352;expected="111d0f678813af4e497030c9fbeb6a469d1bf4d590b308b2c8dc49cc71100de4";break;
                case "Start-M31.md":expectedBytes=2702;expected="7be5b96c8ff782e6463dbec6becf2bea2f0b535d8f1f0d6fc2ac9275c2b77338";break;
                default:return false;
            }
            using(var f=File.OpenRead(entry.FullName))if(f.Length!=expectedBytes || Digest(f)!=expected)return false;
        }
        return true;
    }
    [STAThread] static int Main(string[] args){
        try{
            if(args.Length<2)return 1;
            if(args.Length==2 && args[0]=="--guides-only")return OnlyHistoricalGuides(args[1])?0:16;
            Application.EnableVisualStyles();
            using(var worker=new Acquire(args)){
                if(worker.quiet) worker.Run(); else Application.Run(worker);
                return worker.result;
            }
        }catch(Exception){return 1;}
    }
}

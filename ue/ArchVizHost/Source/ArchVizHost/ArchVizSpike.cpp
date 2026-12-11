// SPDX-License-Identifier: MIT

#include "ArchVizSpike.h"

#include "ArchVizRuntime.h"
#include "Camera/CameraActor.h"
#include "Camera/CameraComponent.h"
#include "Components/LocalLightComponent.h"
#include "Components/PrimitiveComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/World.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "RHIGlobals.h"
#include "Serialization/JsonSerializer.h"
#include "Serialization/JsonWriter.h"
#include "UnrealClient.h"

DEFINE_LOG_CATEGORY_STATIC(LogArchVizSpike, Log, All);

namespace
{
	// Ticks at which each step runs, leaving the one before time to settle.
	constexpr int32 LoadAt = 5;
	constexpr int32 CheckAt = 15;
	constexpr int32 ReloadAt = 20;
	constexpr int32 AfterReload = 30;
	constexpr int32 WarmUp = 300;
	constexpr double SampleSeconds = 20;
	/** A trace starts this far above a solid's top, in cm. */
	constexpr double Above = 0.5;

	TSharedRef<FJsonObject> Pair(const TCHAR* First, int32 A, const TCHAR* Second, int32 B)
	{
		const TSharedRef<FJsonObject> Out = MakeShared<FJsonObject>();
		Out->SetNumberField(First, A);
		Out->SetNumberField(Second, B);
		return Out;
	}

	void SetVariable(const TCHAR* Name, int32 Value)
	{
		if (IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name))
		{
			Variable->Set(Value, ECVF_SetByCode);
		}
	}

	/** A point strictly inside a simple outline. */
	FVector2D Inside(const TArray<FVector2D>& Outline)
	{
		// Cast a vertical line through the middle of the first edge that is
		// not vertical, and take the middle of its first stretch inside.
		for (int32 I = 0; I < Outline.Num(); ++I)
		{
			const FVector2D A = Outline[I], B = Outline[(I + 1) % Outline.Num()];
			if (FMath::IsNearlyEqual(A.X, B.X, 0.01))
			{
				continue;
			}
			const double X = (A.X + B.X) / 2;
			TArray<double> Crossings;
			for (int32 J = 0; J < Outline.Num(); ++J)
			{
				const FVector2D C = Outline[J], D = Outline[(J + 1) % Outline.Num()];
				if ((C.X < X) != (D.X < X))
				{
					Crossings.Add(C.Y + (D.Y - C.Y) * (X - C.X) / (D.X - C.X));
				}
			}
			Crossings.Sort();
			if (Crossings.Num() >= 2)
			{
				return FVector2D(X, (Crossings[0] + Crossings[1]) / 2);
			}
		}
		return Outline[0];
	}
}

AArchVizSpike::AArchVizSpike()
{
	PrimaryActorTick.bCanEverTick = true;
}

bool AArchVizSpike::Load(const FString& PackageDir)
{
	const TUniquePtr<ArchViz::ISceneLoader> Loader = Path == TEXT("A") ? ArchViz::MakeDatasmithLoader()
		: Path == TEXT("B")                                            ? ArchViz::MakeGltfLoader()
																	   : ArchViz::MakeBufferLoader();
	Scene = GetWorld()->SpawnActor<AActor>();
	Loaded = ArchViz::FLoadResult();
	Solids.Reset();
	Lights.Reset();
	if (!Loader->Load(PackageDir, *Scene, Loaded, Error))
	{
		return false;
	}
	// What every path shares is built from scene.json alone.
	FString Json;
	if (!FFileHelper::LoadFileToString(Json, *(PackageDir / TEXT("scene.json"))) ||
		!ArchViz::ParseScene(Json, Parsed, Error))
	{
		return false;
	}
	ArchViz::AddCollision(*Scene, Parsed, Solids);
	ArchViz::AddLights(*Scene, Parsed, Lights);
	ArchViz::StopFixtureShadows(Parsed, Loaded.Elements);
	return true;
}

void AArchVizSpike::CheckCollision()
{
	int32 Hit = 0, Total = 0, Clear = 0, Openings = 0;
	for (const ArchViz::FElement& Element : Parsed.Elements)
	{
		UPrimitiveComponent* Solid = Solids.FindRef(Element.Id);
		for (const ArchViz::FPrism& Prism : Element.Collision)
		{
			const FVector2D P = Inside(Prism.Outline);
			FHitResult Result;
			++Total;
			// Another solid may cover the point: a fixture set into a
			// ceiling. Step past those until this one answers or none does.
			FCollisionQueryParams Params;
			while (GetWorld()->LineTraceSingleByChannel(Result, FVector(P.X, P.Y, Prism.ZMax + Above),
				FVector(P.X, P.Y, Prism.ZMin - Above), ECC_Visibility, Params))
			{
				if (Result.GetComponent() == Solid)
				{
					++Hit;
					break;
				}
				Params.AddIgnoredComponent(Result.GetComponent());
			}
		}
		if (Element.Kind != TEXT("door") && Element.Kind != TEXT("window"))
		{
			continue;
		}
		// Through the opening, across the wall: the door or window box is
		// thin in that direction.
		const USceneComponent* Mesh = Loaded.Elements.FindRef(Element.Id);
		if (!Mesh)
		{
			continue;
		}
		const FBox Box = Mesh->Bounds.GetBox();
		const FVector Size = Box.GetSize(), Middle = Box.GetCenter();
		const FVector Across = Size.X < Size.Y ? FVector(Size.X / 2 + 30, 0, 0) : FVector(0, Size.Y / 2 + 30, 0);
		FHitResult Result;
		++Openings;
		if (!GetWorld()->LineTraceSingleByChannel(Result, Middle - Across, Middle + Across, ECC_Visibility))
		{
			++Clear;
		}
	}
	const TSharedRef<FJsonObject> Out = Pair(TEXT("inside_hit"), Hit, TEXT("inside_total"), Total);
	Out->SetNumberField(TEXT("openings_clear"), Clear);
	Out->SetNumberField(TEXT("openings_total"), Openings);
	Report->SetObjectField(TEXT("collision"), Out);
}

void AArchVizSpike::CheckLights()
{
	int32 Right = 0;
	for (const ArchViz::FLight& Light : Parsed.Lights)
	{
		const ULocalLightComponent* Made = Cast<ULocalLightComponent>(Lights.FindRef(Light.Id));
		if (Made && Made->IsRegistered() && FMath::IsNearlyEqual(Made->Intensity, Light.Lumens, 0.01) &&
			FMath::IsNearlyEqual(Made->Temperature, Light.Kelvin, 0.01) &&
			Made->GetComponentLocation().Equals(Light.Position, 0.01))
		{
			++Right;
		}
	}
	Report->SetObjectField(TEXT("lights"), Pair(TEXT("made"), Right, TEXT("total"), Parsed.Lights.Num()));
}

void AArchVizSpike::SwapMaterials()
{
	TArray<FString> Materials;
	for (const ArchViz::FElement& Element : Parsed.Elements)
	{
		for (const TPair<FString, FString>& Slot : Element.MaterialSlots)
		{
			Materials.AddUnique(Slot.Value);
		}
	}
	Materials.Sort();
	int32 Done = 0, Total = 0;
	const double Start = FPlatformTime::Seconds();
	for (const ArchViz::FElement& Element : Parsed.Elements)
	{
		if (Element.MaterialSlots.IsEmpty() || Materials.Num() < 2)
		{
			continue;
		}
		++Total;
		TArray<FString> Slots;
		Element.MaterialSlots.GetKeys(Slots);
		Slots.Sort();
		// The material after the one in the first slot.
		const int32 At = Materials.IndexOfByKey(Element.MaterialSlots[Slots[0]]);
		const FString& Next = Materials[(At + 1) % Materials.Num()];
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Loaded.Elements.FindRef(Element.Id));
		if (!Mesh || !ArchViz::SetStandInMaterial(*Mesh, Next))
		{
			continue;
		}
		const UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0));
		FLinearColor Color;
		if (Material && Material->GetVectorParameterValue(FName(TEXT("Color")), Color) &&
			Color.Equals(ArchViz::StandInColor(Next)))
		{
			++Done;
		}
	}
	const TSharedRef<FJsonObject> Out = Pair(TEXT("done"), Done, TEXT("total"), Total);
	Out->SetNumberField(TEXT("ms"), (FPlatformTime::Seconds() - Start) * 1000);
	Report->SetObjectField(TEXT("swap"), Out);
}

void AArchVizSpike::Reload()
{
	FString Changed;
	FParse::Value(FCommandLine::Get(), TEXT("ArchVizChanged="), Changed);
	for (const TPair<FString, USceneComponent*>& Element : Loaded.Elements)
	{
		Before.Add(Element.Key, Element.Value->GetComponentLocation());
	}
	const double Start = FPlatformTime::Seconds();
	Scene->Destroy();
	const bool bLoaded = Load(Changed);
	Report->SetNumberField(TEXT("reload_ms"), (FPlatformTime::Seconds() - Start) * 1000);
	if (!bLoaded)
	{
		return;
	}
	int32 Moved = 0;
	for (const TPair<FString, USceneComponent*>& Element : Loaded.Elements)
	{
		const FVector* Was = Before.Find(Element.Key);
		if (Was && !Was->Equals(Element.Value->GetComponentLocation(), 0.01))
		{
			++Moved;
		}
	}
	Report->SetNumberField(TEXT("moved_on_reload"), Moved);
}

void AArchVizSpike::LookAtScene()
{
	APlayerController* Player = GetWorld()->GetFirstPlayerController();
	const ArchViz::FFiducial* A = Parsed.Fiducials.FindByPredicate(
		[](const ArchViz::FFiducial& F) { return F.Name == TEXT("F-A"); });
	const ArchViz::FFiducial* C = Parsed.Fiducials.FindByPredicate(
		[](const ArchViz::FFiducial& F) { return F.Name == TEXT("F-C"); });
	if (!Player || !A || !C)
	{
		return;
	}
	// Inside the room at one corner, looking at the opposite one.
	const FVector Eye = FMath::Lerp(A->Position, C->Position, 0.03) + FVector(0, 0, 180);
	const FVector Target = C->Position + FVector(0, 0, 60);
	// Staying open, the player is put there and can fly from it.
	if (APawn* Pawn = Player->GetPawn(); Pawn && FParse::Param(FCommandLine::Get(), TEXT("ArchVizStay")))
	{
		Pawn->SetActorLocation(Eye);
		Player->SetControlRotation((Target - Eye).Rotation());
		return;
	}
	ACameraActor* Camera =GetWorld()->SpawnActor<ACameraActor>(Eye, (Target - Eye).Rotation());
	Camera->GetCameraComponent()->bConstrainAspectRatio = false;
	Player->SetViewTarget(Camera);
}

void AArchVizSpike::Finish()
{
	if (Error.IsEmpty())
	{
		Report->SetField(TEXT("error"), MakeShared<FJsonValueNull>());
	}
	else
	{
		Report->SetStringField(TEXT("error"), Error);
		UE_LOG(LogArchVizSpike, Error, TEXT("%s"), *Error);
	}
	if (Frames.Num() > 0)
	{
		Frames.Sort();
		double Sum = 0;
		for (const double Ms : Frames)
		{
			Sum += Ms;
		}
		const TSharedRef<FJsonObject> Out = MakeShared<FJsonObject>();
		Out->SetNumberField(TEXT("count"), Frames.Num());
		Out->SetNumberField(TEXT("mean_ms"), Sum / Frames.Num());
		Out->SetNumberField(TEXT("p99_ms"), Frames[FMath::Min(Frames.Num() - 1, Frames.Num() * 99 / 100)]);
		Report->SetObjectField(TEXT("frames"), Out);
	}
	FString Text;
	FJsonSerializer::Serialize(Report.ToSharedRef(), TJsonWriterFactory<>::Create(&Text));
	FString File;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizReport="), File) ||
		!FFileHelper::SaveStringToFile(Text, *File, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM))
	{
		UE_LOG(LogArchVizSpike, Error, TEXT("cannot write the report '%s'"), *File);
	}
	SetActorTickEnabled(false);
	FPlatformMisc::RequestExit(false);
}

void AArchVizSpike::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	++Frame;
	const double Now = FPlatformTime::Seconds();
	const double Delta = Now - LastFrame;
	LastFrame = Now;

	// Staying open: the first package is left as loaded, unchecked.
	if (Frame > LoadAt && FParse::Param(FCommandLine::Get(), TEXT("ArchVizStay")))
	{
		return;
	}

	if (Frame == LoadAt)
	{
		FParse::Value(FCommandLine::Get(), TEXT("ArchVizSpike="), Path);
		Report = MakeShared<FJsonObject>();
		int32 MegaLights = 0;
		FParse::Value(FCommandLine::Get(), TEXT("ArchVizMegaLights="), MegaLights);
		SetVariable(TEXT("r.MegaLights.EnableForProject"), MegaLights);
		Report->SetBoolField(TEXT("megalights"), MegaLights != 0);
		Report->SetBoolField(TEXT("ray_tracing_hardware"), GRHISupportsRayTracing);
		FString Package;
		FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package);
		const double Start = FPlatformTime::Seconds();
		const bool bLoaded = Load(Package);
		Report->SetNumberField(TEXT("load_ms"), (FPlatformTime::Seconds() - Start) * 1000);
		if (!bLoaded)
		{
			Finish();
			return;
		}
		Report->SetNumberField(TEXT("elements"), Loaded.Elements.Num());
		LookAtScene();
	}
	else if (Frame == CheckAt)
	{
		CheckCollision();
		CheckLights();
		SwapMaterials();
	}
	else if (Frame == ReloadAt)
	{
		Reload();
		if (!Error.IsEmpty())
		{
			Finish();
		}
	}
	else if (Frame >= AfterReload)
	{
		if (!FParse::Param(FCommandLine::Get(), TEXT("ArchVizFrames")))
		{
			Finish();
		}
		else if (Frame == AfterReload + WarmUp - 60)
		{
			// What the frame times are of, beside the report. Taken early so
			// that writing it is not sampled.
			FString File;
			FParse::Value(FCommandLine::Get(), TEXT("ArchVizReport="), File);
			FScreenshotRequest::RequestScreenshot(FPaths::ChangeExtension(File, TEXT("png")), false, false);
		}
		else if (Frame >= AfterReload + WarmUp)
		{
			if (Started == 0)
			{
				Started = Now;
				return;
			}
			Frames.Add(Delta * 1000);
			if (Now - Started >= SampleSeconds)
			{
				Finish();
			}
		}
	}
}

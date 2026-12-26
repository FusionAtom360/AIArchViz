// SPDX-License-Identifier: MIT

#include "ArchVizRuntime.h"

#include "ArchVizAssets.h"
#include "ArchVizLoadCommon.h"
#include "Components/PrimitiveComponent.h"
#include "ConstrainedDelaunay2.h"
#include "Polygon2.h"
#include "Components/PointLightComponent.h"
#include "Components/RectLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Engine/CollisionProfile.h"
#include "Engine/TextureLightProfile.h"
#include "GameFramework/Actor.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "IImageWrapper.h"
#include "IImageWrapperModule.h"
#include "Misc/Crc.h"
#include "Modules/ModuleManager.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** The element's own actor, or `Owner` when it has none. */
		AActor& Holder(AActor& Owner, const TMap<FString, AActor*>& Actors, const FString& Id)
		{
			AActor* Actor = Actors.FindRef(Id);
			return Actor ? *Actor : Owner;
		}
	}

	void AddCollision(AActor& Owner, const FScene& Scene, TMap<FString, UPrimitiveComponent*>& Out,
		const TMap<FString, AActor*>& Actors)
	{
		for (const FElement& Element : Scene.Elements)
		{
			// The faces of every prism as one triangle mesh. Convex solids are
			// not used: a world query does not find them on this component.
			TArray<FVector> Corners;
			TArray<int32> Faces;
			for (const FPrism& Prism : Element.Collision)
			{
				const auto Add = [&](const FVector2D& P, double Z) {
					return Corners.Add(FVector(P.X, P.Y, Z) - Element.Translation);
				};

				// The two ends. Not an ear clipper: the engine's cuts across a
				// notch whose corner lies on a diagonal.
				UE::Geometry::TConstrainedDelaunay2<double> Ends;
				Ends.Add(UE::Geometry::TPolygon2<double>(Prism.Outline));
				Ends.Triangulate();
				for (const double Z : { Prism.ZMin, Prism.ZMax })
				{
					const int32 First = Corners.Num();
					for (const FVector2D& P : Ends.Vertices)
					{
						Add(P, Z);
					}
					for (const UE::Geometry::FIndex3i& End : Ends.Triangles)
					{
						Faces.Append({ First + End.A, First + End.B, First + End.C });
					}
				}

				const int32 First = Corners.Num();
				const int32 Count = Prism.Outline.Num();
				for (const double Z : { Prism.ZMin, Prism.ZMax })
				{
					for (const FVector2D& P : Prism.Outline)
					{
						Add(P, Z);
					}
				}
				for (int32 I = 0; I < Count; ++I)
				{
					const int32 J = (I + 1) % Count;
					Faces.Append({ First + I, First + J, First + Count + J });
					Faces.Append({ First + I, First + Count + J, First + Count + I });
				}
			}
			if (Faces.IsEmpty())
			{
				continue;
			}
			AActor& Actor = Holder(Owner, Actors, Element.Id);
			UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(&Actor);
			Component->bUseComplexAsSimpleCollision = true;
			Component->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
			Component->SetVisibility(false);
			Attach(Actor, *Component, Element.Translation);
			Component->CreateMeshSection_LinearColor(0, Corners, Faces, TArray<FVector>(), TArray<FVector2D>(),
				TArray<FLinearColor>(), TArray<FProcMeshTangent>(), true);
			Out.Add(Element.Id, Component);
		}
	}

	void StopFixtureShadows(const FScene& Scene, const TMap<FString, USceneComponent*>& Elements)
	{
		for (const FLight& Light : Scene.Lights)
		{
			if (UPrimitiveComponent* Fixture = Cast<UPrimitiveComponent>(Elements.FindRef(Light.Id)))
			{
				Fixture->SetCastShadow(false);
			}
		}
	}

	void AddLights(AActor& Owner, const FScene& Scene, TMap<FString, ULightComponent*>& Out,
		const TMap<FString, AActor*>& Actors, const TMap<FString, UTextureLightProfile*>& Profiles)
	{
		for (const FLight& Light : Scene.Lights)
		{
			AActor& Actor = Holder(Owner, Actors, Light.Id);
			ULocalLightComponent* Component = nullptr;
			// The profile is the whole distribution: no cone or emitter area.
			UTextureLightProfile* Profile = Profiles.FindRef(Light.Id);
			switch (Profile ? ELight::Point : Light.Kind)
			{
			case ELight::Point:
				Component = NewObject<UPointLightComponent>(&Actor);
				break;
			case ELight::Spot:
				Component = NewObject<USpotLightComponent>(&Actor);
				break;
			case ELight::Rect:
				Component = NewObject<URectLightComponent>(&Actor);
				break;
			}
			// A light component looks along +X.
			if (Profile)
			{
				// Nadir down, the 0 degree plane east at no turn (DEC-456).
				Component->SetRelativeRotation(FRotator(-90, 90 - 90 * Light.Turns, 0));
				Component->IESTexture = Profile;
			}
			else if (Light.Kind != ELight::Point)
			{
				Component->SetRelativeRotation(FRotator(-90, 0, 0));
			}
			Component->IntensityUnits = ELightUnits::Lumens;
			Component->Intensity = static_cast<float>(Light.Lumens);
			Component->bUseTemperature = true;
			Component->Temperature = static_cast<float>(Light.Kelvin);
			if (!Profile)
			{
				ShapeLight(*Component, Light);
			}
			Attach(Actor, *Component, Light.Position);
			Out.Add(Light.Id, Component);
		}
	}

	FLinearColor StandInColor(const FString& MaterialId)
	{
		if (MaterialId.IsEmpty())
		{
			return FLinearColor(0.5f, 0.5f, 0.5f);
		}
		const uint32 Hash = FCrc::StrCrc32(*MaterialId);
		return FLinearColor::MakeFromHSV8(static_cast<uint8>(Hash), static_cast<uint8>(128 + (Hash >> 8) % 100), 220);
	}

	namespace
	{
		/** The map kinds of scene.json the master material has a slot for. */
		struct FMapSlot
		{
			const TCHAR* Kind;
			const TCHAR* Texture;
			const TCHAR* Use;
			/** Base color is sRGB; the others are data. */
			bool bSrgb;
		};

		const FMapSlot MapSlots[] = {
			{ TEXT("base_color"), TEXT("BaseColorTexture"), TEXT("UseBaseColorMap"), true },
			{ TEXT("normal"), TEXT("NormalTexture"), TEXT("UseNormalMap"), false },
			{ TEXT("roughness"), TEXT("RoughnessTexture"), TEXT("UseRoughnessMap"), false },
			{ TEXT("metallic"), TEXT("MetallicTexture"), TEXT("UseMetallicMap"), false },
			{ TEXT("ambient_occlusion"), TEXT("AmbientOcclusionTexture"), TEXT("UseAmbientOcclusionMap"), false },
		};

		/** The checker in the material id's stand-in color; null without the master material. */
		UMaterialInstanceDynamic* MakeStandIn(UObject& Outer, const FString& MaterialId)
		{
			UMaterialInstanceDynamic* Material = MakeMasterInstance(Outer);
			if (!Material)
			{
				return nullptr;
			}
			Material->SetScalarParameterValue(TEXT("Checker"), 1);
			Material->SetScalarParameterValue(TEXT("TileWidth"), TileSizeCm);
			Material->SetScalarParameterValue(TEXT("TileHeight"), TileSizeCm);
			Material->SetVectorParameterValue(TEXT("Color"), StandInColor(MaterialId));
			return Material;
		}

		/** A PNG file's bytes as a texture; null with `Why` when they cannot be. */
		UTexture2D* ReadTexture(const TArray<uint8>& Bytes, bool bSrgb, FString& Why)
		{
			IImageWrapperModule& Module = FModuleManager::LoadModuleChecked<IImageWrapperModule>(TEXT("ImageWrapper"));
			const TSharedPtr<IImageWrapper> Wrapper = Module.CreateImageWrapper(EImageFormat::PNG);
			TArray64<uint8> Raw;
			if (!Wrapper || !Wrapper->SetCompressed(Bytes.GetData(), Bytes.Num()) || Wrapper->GetBitDepth() != 8 ||
				Wrapper->GetWidth() <= 0 || Wrapper->GetHeight() <= 0)
			{
				Why = TEXT("file is not a readable 8-bit PNG");
				return nullptr;
			}
			const ERGBFormat Format = Wrapper->GetFormat();
			const int32 Channels = Format == ERGBFormat::Gray ? 1 : 4;
			if ((Format != ERGBFormat::Gray && Format != ERGBFormat::BGRA && Format != ERGBFormat::RGBA) ||
				!Wrapper->GetRaw(Raw) || Raw.Num() != static_cast<int64>(Wrapper->GetWidth()) * Wrapper->GetHeight() * Channels)
			{
				Why = TEXT("file is not a readable 8-bit PNG");
				return nullptr;
			}
			// To BGRA, the transient texture's format.
			TArray64<uint8> Pixels;
			Pixels.SetNumUninitialized(static_cast<int64>(Wrapper->GetWidth()) * Wrapper->GetHeight() * 4);
			for (int64 I = 0; I < Raw.Num() / Channels; ++I)
			{
				const uint8* From = Raw.GetData() + I * Channels;
				uint8* To = Pixels.GetData() + I * 4;
				if (Format == ERGBFormat::Gray)
				{
					To[0] = To[1] = To[2] = From[0];
					To[3] = 255;
				}
				else
				{
					To[0] = Format == ERGBFormat::RGBA ? From[2] : From[0];
					To[1] = From[1];
					To[2] = Format == ERGBFormat::RGBA ? From[0] : From[2];
					To[3] = From[3];
				}
			}
			UTexture2D* Texture = UTexture2D::CreateTransient(
				Wrapper->GetWidth(), Wrapper->GetHeight(), PF_B8G8R8A8, NAME_None, Pixels);
			if (!Texture)
			{
				Why = TEXT("image cannot be used as a texture");
				return nullptr;
			}
			Texture->SRGB = bSrgb;
			Texture->AddressX = TA_Wrap;
			Texture->AddressY = TA_Wrap;
			Texture->Filter = TF_Trilinear;
			Texture->UpdateResource();
			return Texture;
		}
	}

	UMaterialInstanceDynamic* MakeMasterInstance(UObject& Outer, const TCHAR* Master)
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(
			nullptr, *FString::Printf(TEXT("/ArchVizBridge/%s.%s"), Master, Master));
		if (!Base)
		{
			return nullptr;
		}
		UMaterialInstanceDynamic* Material = UMaterialInstanceDynamic::Create(Base, &Outer);
		for (const FMapSlot& Slot : MapSlots)
		{
			Material->SetScalarParameterValue(Slot.Use, 0);
		}
		return Material;
	}

	UTexture2D* MakePngTexture(const TArray<uint8>& Bytes, bool bSrgb, FString& Why)
	{
		return ReadTexture(Bytes, bSrgb, Why);
	}

	TSharedRef<FMaterialSet> FMaterialSet::Load(const FScene& Scene, FAssetSet& Assets)
	{
		TSharedRef<FMaterialSet> Out = MakeShared<FMaterialSet>();
		for (const FMaterial& Material : Scene.Materials)
		{
			FLook& Look = Out->Looks.Add(Material.Id);
			Look.Material = Material;
			FString Why;
			// A Proxy never shows its maps, which the package does not hold.
			if (Material.Fidelity != TEXT("proxy") && !Material.Textures.IsEmpty())
			{
				Look.bTextured = true;
				for (const FMapSlot& Slot : MapSlots)
				{
					const FString* Path = Material.Textures.Find(Slot.Kind);
					UTexture2D* Texture = Path ? Assets.Texture(*Path, Slot.bSrgb, Why) : nullptr;
					if (Path && !Texture)
					{
						Look.bTextured = false;
						Why = FString::Printf(TEXT("%s: %s"), **Path, *Why);
						break;
					}
					if (Texture)
					{
						Look.Maps.Add(Slot.Texture, TStrongObjectPtr<UTexture2D>(Texture));
					}
				}
			}
			if (!Look.bTextured)
			{
				Look.Maps.Empty();
				if (!Why.IsEmpty())
				{
					Out->NoteLines.Add({ Material.Name, TEXT("material"), TEXT("material"),
						FString::Printf(TEXT("Proxy (%s)"), *Why) });
				}
			}
		}
		return Out;
	}

	TArray<TPair<FString, bool>> FMaterialSet::Textures(const FScene& Scene)
	{
		TArray<TPair<FString, bool>> Out;
		for (const FMaterial& Material : Scene.Materials)
		{
			if (Material.Fidelity == TEXT("proxy"))
			{
				continue;
			}
			for (const FMapSlot& Slot : MapSlots)
			{
				if (const FString* Path = Material.Textures.Find(Slot.Kind))
				{
					Out.AddUnique({ *Path, Slot.bSrgb });
				}
			}
		}
		return Out;
	}

	bool FMaterialSet::Apply(UPrimitiveComponent& Component, const FString& MaterialId) const
	{
		const FLook* Look = Looks.Find(MaterialId);
		if (!Look)
		{
			return SetStandInMaterial(Component, MaterialId);
		}
		UMaterialInstanceDynamic* Instance = MakeInstance(Component, *Look);
		if (!Instance)
		{
			return false;
		}
		for (int32 I = 0; I < FMath::Max(1, Component.GetNumMaterials()); ++I)
		{
			Component.SetMaterial(I, Instance);
		}
		return true;
	}

	UMaterialInstanceDynamic* FMaterialSet::MakeInstance(UObject& Outer, const FLook& Look)
	{
		const FMaterial& Material = Look.Material;
		if (Material.bTransparent)
		{
			return MakeGlassInstance(Outer, Material);
		}
		UMaterialInstanceDynamic* Instance = MakeMasterInstance(Outer);
		if (!Instance)
		{
			return nullptr;
		}
		Instance->SetScalarParameterValue(TEXT("Checker"), 0);
		Instance->SetVectorParameterValue(TEXT("Color"), FLinearColor::FromSRGBColor(Material.BaseColor));
		Instance->SetScalarParameterValue(TEXT("Roughness"), Material.Roughness);
		Instance->SetScalarParameterValue(TEXT("Metallic"), Material.Metallic);
		Instance->SetScalarParameterValue(TEXT("TileWidth"),
			static_cast<float>(Material.bHasTile ? Material.TileWidthCm : DefaultTileCm));
		Instance->SetScalarParameterValue(TEXT("TileHeight"),
			static_cast<float>(Material.bHasTile ? Material.TileHeightCm : DefaultTileCm));
		for (const FMapSlot& Slot : MapSlots)
		{
			if (const TStrongObjectPtr<UTexture2D>* Texture = Look.Maps.Find(Slot.Texture))
			{
				Instance->SetTextureParameterValue(Slot.Texture, Texture->Get());
				Instance->SetScalarParameterValue(Slot.Use, 1);
			}
		}
		return Instance;
	}

	bool SetStandInMaterial(UPrimitiveComponent& Component, const FString& MaterialId)
	{
		UMaterialInstanceDynamic* Material = MakeStandIn(Component, MaterialId);
		if (!Material)
		{
			return false;
		}
		for (int32 I = 0; I < FMath::Max(1, Component.GetNumMaterials()); ++I)
		{
			Component.SetMaterial(I, Material);
		}
		return true;
	}

	bool FMaterialSet::ApplySection(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const
	{
		if (Looks.Contains(MaterialId))
		{
			return ApplyAt(Component, Section, MaterialId);
		}
		UMaterialInstanceDynamic* Material = MakeStandIn(Component, MaterialId);
		if (!Material)
		{
			return false;
		}
		Component.SetMaterial(Section, Material);
		return true;
	}
}
